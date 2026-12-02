<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useHead } from '@unhead/vue'
import { useIntervalFn } from '@vueuse/core'

import ChannelState from '@/components/channel/ChannelState.vue'
import ChannelZone from '@/components/channel/ChannelZone.vue'
import ServerOverview from '@/components/system/ServerOverview.vue'

import { stringFormatter } from '@/composables/helper'
import { useChannelNav } from '@/composables/useChannelNav'
import { usePolling } from '@/composables/usePolling'
import { isWebSource } from '@/composables/webPages'
import { useAuth } from '@/stores/auth'
import { useChannelStatus, type ChannelStatus } from '@/stores/channelStatus'
import { useConfig } from '@/stores/config'

const { t } = useI18n()
const { filename, secToHMS } = stringFormatter()
const { sections, sectionLink } = useChannelNav()

const authStore = useAuth()
const configStore = useConfig()
const statusStore = useChannelStatus()

const search = ref('')
const now = ref(Date.now())

useIntervalFn(() => {
    now.value = Date.now()
}, 1000)

useHead({
    title: computed(() => t('nav.channels')),
})

usePolling(() => statusStore.refresh(), 5000)

const channels = computed(() => {
    const term = search.value.trim().toLowerCase()

    if (!term) return configStore.channels

    return configStore.channels.filter(
        (channel) => channel.name.toLowerCase().includes(term) || String(channel.id) === term,
    )
})

const stoppedCount = computed(
    () => configStore.channels.filter((channel) => statusStore.byId[channel.id]?.state === 'stopped').length,
)

function isOnAir(status?: ChannelStatus) {
    return status?.state === 'onair' || status?.state === 'live'
}

function nowPlaying(status?: ChannelStatus) {
    if (!status || !isOnAir(status)) return ''
    if (status.state === 'live') return status.ingestName || t('control.ingest')

    return status.title || (isWebSource(status.source) ? t('web.page') : filename(status.source))
}

/** The clip position, advanced locally between two readings. */
function elapsed(status: ChannelStatus) {
    const sinceRead = Math.max(0, (now.value - status.readAt) / 1000)

    return Math.min(status.length, status.elapsed + sinceRead)
}

function progress(status?: ChannelStatus) {
    if (!status || status.state !== 'onair' || !(status.length > 0)) return undefined

    return Math.min(100, Math.max(0, (elapsed(status) / status.length) * 100))
}

function remaining(status?: ChannelStatus) {
    if (!status || status.state !== 'onair' || !(status.length > 0)) return ''

    return secToHMS(Math.max(0, status.length - elapsed(status)))
}
</script>
<template>
    <div class="home">
        <h1 class="sr-only">{{ t('nav.overview') }}</h1>

        <ServerOverview v-if="configStore.channels.length > 0" class="home-server">
            <template #title>
                <h2 class="section-title">{{ t('home.server') }}</h2>
            </template>
            <template #actions>
                <RouterLink :to="{ name: 'settings-status' }" class="link link-hover text-sm">
                    {{ t('home.details') }}
                </RouterLink>
            </template>
        </ServerOverview>

        <section class="home-channels" aria-labelledby="channels-title">
            <header class="flex flex-wrap items-end gap-3 mb-4">
                <div class="grow">
                    <h2 id="channels-title" class="section-title">{{ t('nav.channels') }}</h2>
                    <p class="text-sm text-base-content/70" role="status">
                        {{ t('home.summary', { onair: statusStore.onAirCount, stopped: stoppedCount }) }}
                    </p>
                </div>
                <label v-if="configStore.channels.length > 6" class="input input-sm w-full xs:w-64">
                    <i class="bi-search text-base-content/60" aria-hidden="true" />
                    <input
                        v-model="search"
                        type="search"
                        :placeholder="t('home.search')"
                        :aria-label="t('home.search')"
                    />
                </label>
                <RouterLink
                    v-if="authStore.role === 'global_admin'"
                    :to="{ name: 'settings-channels' }"
                    class="btn btn-sm"
                >
                    <i class="bi-gear" aria-hidden="true" />
                    {{ t('home.manage') }}
                </RouterLink>
            </header>

            <ul class="channel-grid">
                <li v-for="channel in channels" :key="channel.id" class="channel-card">
                    <RouterLink
                        :to="sectionLink('player', channel.id)"
                        class="channel-body"
                        :aria-label="t('home.open', { name: channel.name })"
                    >
                        <div class="flex items-center gap-2">
                            <ChannelState :state="statusStore.byId[channel.id]?.state" />
                            <span class="ms-auto text-xs text-base-content/60 tabular-nums">#{{ channel.id }}</span>
                        </div>

                        <h2 class="text-xl font-semibold truncate mt-3" :title="channel.name">{{ channel.name }}</h2>
                        <ChannelZone :zone="channel.timezone" time class="max-w-full text-xs text-base-content/70" />

                        <div class="now-playing">
                            <template v-if="isOnAir(statusStore.byId[channel.id])">
                                <i
                                    :class="
                                        statusStore.byId[channel.id]?.state === 'live' ? 'bi-broadcast' : 'bi-play-fill'
                                    "
                                    aria-hidden="true"
                                />
                                <span class="truncate" :title="nowPlaying(statusStore.byId[channel.id])">
                                    {{ nowPlaying(statusStore.byId[channel.id]) || t('control.noClip') }}
                                </span>
                                <span
                                    v-if="remaining(statusStore.byId[channel.id])"
                                    class="ms-auto tabular-nums flex-none"
                                >
                                    -{{ remaining(statusStore.byId[channel.id]) }}
                                </span>
                            </template>
                            <span v-else-if="statusStore.byId[channel.id]" class="text-base-content/60">
                                {{
                                    statusStore.byId[channel.id]?.state === 'unknown'
                                        ? t('home.unknown')
                                        : t('home.stopped')
                                }}
                            </span>
                            <span v-else class="skeleton h-4 w-2/3" />
                        </div>

                        <div class="clip-progress" aria-hidden="true">
                            <div
                                class="clip-progress-fill"
                                :class="{ 'is-live': statusStore.byId[channel.id]?.state === 'live' }"
                                :style="{
                                    width: `${
                                        statusStore.byId[channel.id]?.state === 'live'
                                            ? 100
                                            : (progress(statusStore.byId[channel.id]) ?? 0)
                                    }%`,
                                }"
                            />
                        </div>
                    </RouterLink>

                    <nav class="channel-links" :aria-label="channel.name">
                        <RouterLink
                            v-for="section in sections"
                            :key="section.key"
                            :to="sectionLink(section.route, channel.id)"
                            class="channel-link"
                        >
                            <i :class="section.icon" aria-hidden="true" />
                            <span>{{ section.label }}</span>
                        </RouterLink>
                    </nav>
                </li>
            </ul>

            <p v-if="channels.length === 0" class="text-base-content/70 py-10 text-center">
                {{ t('home.noMatch') }}
            </p>
        </section>
    </div>
</template>
<style scoped>
.home {
    display: flex;
    flex-direction: column;
    gap: 2rem;
    width: 100%;
    max-width: 100rem;
    margin: 0 auto;
    padding: 1rem;
}

/* On small screens the channels come first; the server follows below. */
.home-server {
    order: 2;
}

@media (min-width: 64rem) {
    .home {
        padding: 1.75rem 2rem 3rem;
    }

    .home-server {
        order: 0;
    }
}

.channel-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 22rem), 1fr));
    gap: 1rem;
}

.channel-card {
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow: hidden;
    border: 1px solid color-mix(in oklab, var(--color-base-content) 12%, transparent);
    border-radius: 0.75rem;
    background: var(--color-base-100);
    transition:
        border-color 150ms ease,
        box-shadow 150ms ease;
}

.channel-card:hover,
.channel-card:focus-within {
    border-color: color-mix(in oklab, var(--color-accent) 70%, transparent);
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.14);
}

.channel-body {
    display: block;
    padding: 1rem 1rem 0;
    cursor: pointer;
}

.now-playing {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-height: 1.5rem;
    margin-top: 0.25rem;
    font-size: 14px;
}

.clip-progress {
    height: 4px;
    margin-top: 0.75rem;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in oklab, var(--color-base-content) 10%, transparent);
}

.clip-progress-fill {
    height: 100%;
    border-radius: inherit;
    background: var(--color-success);
    transition: width 1s linear;
}

.clip-progress-fill.is-live {
    background: var(--color-error);
}

.channel-links {
    display: flex;
    margin-top: 0.75rem;
    border-top: 1px solid color-mix(in oklab, var(--color-base-content) 10%, transparent);
}

.channel-link {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.15rem;
    min-width: 0;
    min-height: 52px;
    padding: 0.25rem;
    color: color-mix(in oklab, var(--color-base-content) 70%, transparent);
    font-size: 12px;
    transition:
        background-color 150ms ease,
        color 150ms ease;
}

.channel-link > i {
    font-size: 16px;
}

.channel-link > span {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.channel-link:hover {
    background: color-mix(in oklab, var(--color-base-content) 7%, transparent);
    color: var(--color-base-content);
}

@media (prefers-reduced-motion: reduce) {
    .clip-progress-fill {
        transition: none;
    }
}
</style>
