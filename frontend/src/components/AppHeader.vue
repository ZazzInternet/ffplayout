<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { onClickOutside, onKeyStroke } from '@vueuse/core'

import ChannelState from '@/components/channel/ChannelState.vue'
import { zoneOffset } from '@/composables/channelZone'

import { useChannelNav } from '@/composables/useChannelNav'
import { usePreferences } from '@/composables/usePreferences'
import { useAuth } from '@/stores/auth'
import { useChannelStatus } from '@/stores/channelStatus'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()

const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const statusStore = useChannelStatus()

const { sections, channel, activeSection, sectionLink, switchLink } = useChannelNav()
const { toggleTheme } = usePreferences()

const channelMenu = ref<HTMLElement>()
const userMenu = ref<HTMLElement>()
const openMenu = ref<'channel' | 'user' | 'drawer'>()

const username = computed(() => configStore.configUser?.username ?? '')
const initial = computed(() => username.value.charAt(0).toUpperCase() || '?')
const roleLabel = computed(() => (authStore.role ? t(`roles.${authStore.role}`) : ''))

/** What the compact header shows instead of the navigation. */
const pageTitle = computed(() => {
    if (channel.value) return channel.value.name
    if (route.meta.area === 'settings') return t('nav.system')

    return t('nav.channels')
})

function toggle(menu: 'channel' | 'user' | 'drawer') {
    openMenu.value = openMenu.value === menu ? undefined : menu

    // The states are only read on demand here; the overview keeps them current.
    if (openMenu.value === 'channel' || openMenu.value === 'drawer') void statusStore.refresh()
}

function close() {
    openMenu.value = undefined
}

onClickOutside(channelMenu, () => {
    if (openMenu.value === 'channel') close()
})

onClickOutside(userMenu, () => {
    if (openMenu.value === 'user') close()
})

onKeyStroke('Escape', close)

watch(() => route.fullPath, close)

watch(
    () => openMenu.value === 'drawer',
    (open) => {
        document.body.style.overflow = open ? 'hidden' : ''
    },
)

async function logout() {
    close()
    await authStore.logout()
    await router.push({ name: 'login' })
}
</script>
<template>
    <header class="app-header">
        <button
            type="button"
            class="header-button only-compact"
            :aria-label="t('nav.menu')"
            :aria-expanded="openMenu === 'drawer'"
            @click="toggle('drawer')"
        >
            <i class="bi-list text-2xl" aria-hidden="true" />
        </button>

        <RouterLink :to="{ name: 'home' }" class="brand" :aria-label="t('nav.overview')">
            <img src="@/assets/images/ffplayout-small.png" alt="" width="28" height="28" />
        </RouterLink>

        <div class="lg:hidden min-w-0 grow px-1 leading-tight">
            <div class="truncate font-semibold">{{ pageTitle }}</div>
            <div v-if="channel && activeSection" class="truncate text-xs text-base-content/60">
                {{ activeSection.label }}
            </div>
        </div>

        <nav class="hidden lg:flex items-stretch h-full min-w-0 grow" :aria-label="t('nav.main')">
            <RouterLink
                :to="{ name: 'home' }"
                class="nav-tab"
                :class="{ 'is-active': route.meta.area === 'home' }"
                :aria-current="route.meta.area === 'home' ? 'page' : undefined"
            >
                <i class="bi-grid-1x2" aria-hidden="true" />
                {{ t('nav.channels') }}
            </RouterLink>

            <template v-if="channel">
                <i class="bi-chevron-right self-center text-xs text-base-content/40" aria-hidden="true" />

                <div ref="channelMenu" class="relative flex items-center px-1">
                    <button
                        type="button"
                        class="channel-switch"
                        aria-haspopup="menu"
                        :aria-expanded="openMenu === 'channel'"
                        :title="t('nav.switchChannel')"
                        @click="toggle('channel')"
                    >
                        <ChannelState :state="statusStore.byId[channel.id]?.state" dot-only />
                        <span class="truncate font-semibold">{{ channel.name }}</span>
                        <i class="bi-chevron-expand text-xs text-base-content/60" aria-hidden="true" />
                    </button>

                    <div v-if="openMenu === 'channel'" class="menu-panel left-1 w-72" role="menu">
                        <div class="menu-heading">{{ t('nav.switchChannel') }}</div>
                        <div class="max-h-[60vh] overflow-y-auto">
                            <RouterLink
                                v-for="item in configStore.channels"
                                :key="item.id"
                                :to="switchLink(item.id)"
                                class="menu-row"
                                :class="{ 'is-current': item.id === channel.id }"
                                role="menuitem"
                            >
                                <ChannelState :state="statusStore.byId[item.id]?.state" dot-only />
                                <span class="truncate grow">{{ item.name }}</span>
                                <span class="shrink-0 text-xs tabular-nums text-base-content/60" :title="item.timezone">
                                    {{ zoneOffset(item.timezone || 'UTC') }}
                                </span>
                                <i v-if="item.id === channel.id" class="bi-check-lg" aria-hidden="true" />
                            </RouterLink>
                        </div>
                        <div class="menu-divider" />
                        <RouterLink :to="{ name: 'home' }" class="menu-row" role="menuitem">
                            <i class="bi-grid-1x2" aria-hidden="true" />
                            {{ t('nav.allChannels') }}
                        </RouterLink>
                    </div>
                </div>

                <span class="self-center h-5 w-px bg-base-content/15 mx-1" aria-hidden="true" />

                <RouterLink
                    v-for="section in sections"
                    :key="section.key"
                    :to="sectionLink(section.route, channel.id)"
                    class="nav-tab"
                    :class="{ 'is-active': section.key === activeSection?.key }"
                    :aria-current="section.key === activeSection?.key ? 'page' : undefined"
                >
                    <i :class="section.icon" aria-hidden="true" />
                    {{ section.label }}
                </RouterLink>
            </template>
        </nav>

        <div class="flex items-center gap-1 flex-none">
            <RouterLink
                :to="{ name: 'settings-account' }"
                class="header-button"
                :class="{ 'is-active': route.meta.area === 'settings' }"
                :title="t('nav.systemHelp')"
            >
                <i class="bi-gear text-lg" aria-hidden="true" />
                <span class="hidden xl:inline">{{ t('nav.system') }}</span>
            </RouterLink>

            <button
                type="button"
                class="header-button"
                :aria-label="indexStore.darkMode ? t('nav.lightTheme') : t('nav.darkTheme')"
                :title="indexStore.darkMode ? t('nav.lightTheme') : t('nav.darkTheme')"
                @click="toggleTheme"
            >
                <i :class="indexStore.darkMode ? 'bi-brightness-high' : 'bi-moon'" class="text-lg" aria-hidden="true" />
            </button>

            <div ref="userMenu" class="relative">
                <button
                    type="button"
                    class="header-button"
                    aria-haspopup="menu"
                    :aria-expanded="openMenu === 'user'"
                    :aria-label="t('nav.account')"
                    @click="toggle('user')"
                >
                    <span class="avatar-initial" aria-hidden="true">{{ initial }}</span>
                    <span class="hidden xl:inline max-w-32 truncate">{{ username }}</span>
                </button>

                <div v-if="openMenu === 'user'" class="menu-panel right-0 w-64" role="menu">
                    <div class="px-3 py-2">
                        <div class="font-semibold truncate">{{ username }}</div>
                        <div class="text-xs text-base-content/60">{{ roleLabel }}</div>
                    </div>
                    <div class="menu-divider" />
                    <RouterLink :to="{ name: 'settings-account' }" class="menu-row" role="menuitem">
                        <i class="bi-person" aria-hidden="true" />
                        {{ t('settings.account') }}
                    </RouterLink>
                    <RouterLink :to="{ name: 'settings-appearance' }" class="menu-row" role="menuitem">
                        <i class="bi-translate" aria-hidden="true" />
                        {{ t('settings.appearance') }}
                    </RouterLink>
                    <div class="menu-divider" />
                    <button type="button" class="menu-row w-full" role="menuitem" @click="logout">
                        <i class="bi-box-arrow-right" aria-hidden="true" />
                        {{ t('button.logout') }}
                    </button>
                </div>
            </div>
        </div>
    </header>

    <Transition name="drawer">
        <div v-if="openMenu === 'drawer'" class="drawer-layer lg:hidden">
            <div class="drawer-backdrop" @click="close" />
            <nav class="drawer-panel" :aria-label="t('nav.main')">
                <div class="flex items-center gap-2 px-3 h-13 flex-none border-b border-base-content/10">
                    <img src="@/assets/images/ffplayout-small.png" alt="" width="28" height="28" />
                    <span class="font-semibold grow">ffplayout</span>
                    <button type="button" class="header-button" :aria-label="t('close')" @click="close">
                        <i class="bi-x-lg text-lg" aria-hidden="true" />
                    </button>
                </div>

                <div class="overflow-y-auto grow p-2">
                    <RouterLink
                        :to="{ name: 'home' }"
                        class="menu-row"
                        :class="{ 'is-current': route.meta.area === 'home' }"
                    >
                        <i class="bi-grid-1x2" aria-hidden="true" />
                        {{ t('nav.overview') }}
                    </RouterLink>

                    <template v-if="channel">
                        <div class="menu-heading mt-3">{{ channel.name }}</div>
                        <RouterLink
                            v-for="section in sections"
                            :key="section.key"
                            :to="sectionLink(section.route, channel.id)"
                            class="menu-row"
                            :class="{ 'is-current': section.key === activeSection?.key }"
                            :aria-current="section.key === activeSection?.key ? 'page' : undefined"
                        >
                            <i :class="section.icon" aria-hidden="true" />
                            {{ section.label }}
                        </RouterLink>
                    </template>

                    <div class="menu-heading mt-3">{{ t('nav.channels') }}</div>
                    <RouterLink
                        v-for="item in configStore.channels"
                        :key="item.id"
                        :to="switchLink(item.id)"
                        class="menu-row"
                    >
                        <ChannelState :state="statusStore.byId[item.id]?.state" dot-only />
                        <span class="truncate grow">{{ item.name }}</span>
                        <i v-if="item.id === channel?.id" class="bi-check-lg" aria-hidden="true" />
                    </RouterLink>

                    <div class="menu-divider my-2" />
                    <RouterLink
                        :to="{ name: 'settings-account' }"
                        class="menu-row"
                        :class="{ 'is-current': route.meta.area === 'settings' }"
                    >
                        <i class="bi-gear" aria-hidden="true" />
                        {{ t('nav.system') }}
                    </RouterLink>
                    <button type="button" class="menu-row w-full" @click="logout">
                        <i class="bi-box-arrow-right" aria-hidden="true" />
                        {{ t('button.logout') }}
                    </button>
                </div>
            </nav>
        </div>
    </Transition>
</template>
<style scoped>
.app-header {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    height: 52px;
    padding: 0 0.5rem;
    background: var(--color-base-100);
    border-bottom: 1px solid color-mix(in oklab, var(--color-base-content) 12%, transparent);
}

.brand {
    display: flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 44px;
    height: 44px;
    border-radius: 0.5rem;
}

.header-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    min-width: 44px;
    height: 40px;
    padding: 0 0.6rem;
    border-radius: 0.5rem;
    color: color-mix(in oklab, var(--color-base-content) 80%, transparent);
    cursor: pointer;
    transition:
        background-color 150ms ease,
        color 150ms ease;
}

@media (min-width: 64rem) {
    .header-button.only-compact {
        display: none;
    }
}

.header-button:hover,
.header-button.is-active {
    background: color-mix(in oklab, var(--color-base-content) 9%, transparent);
    color: var(--color-base-content);
}

.header-button.is-active {
    box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--color-accent) 60%, transparent);
}

.nav-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0 0.75rem;
    white-space: nowrap;
    color: color-mix(in oklab, var(--color-base-content) 70%, transparent);
    transition: color 150ms ease;
}

.nav-tab:hover {
    color: var(--color-base-content);
}

.nav-tab::after {
    content: '';
    position: absolute;
    left: 0.6rem;
    right: 0.6rem;
    bottom: 0;
    height: 2px;
    border-radius: 2px 2px 0 0;
    background: transparent;
    transition: background-color 150ms ease;
}

.nav-tab:hover::after {
    background: color-mix(in oklab, var(--color-base-content) 25%, transparent);
}

.nav-tab.is-active {
    color: var(--color-base-content);
    font-weight: 600;
}

.nav-tab.is-active::after {
    background: var(--color-accent);
}

.channel-switch {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    max-width: 15rem;
    height: 36px;
    padding: 0 0.6rem;
    border: 1px solid color-mix(in oklab, var(--color-base-content) 18%, transparent);
    border-radius: 0.5rem;
    background: var(--color-base-200);
    cursor: pointer;
    transition: border-color 150ms ease;
}

.channel-switch:hover,
.channel-switch[aria-expanded='true'] {
    border-color: color-mix(in oklab, var(--color-base-content) 40%, transparent);
}

.avatar-initial {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: color-mix(in oklab, var(--color-accent) 22%, transparent);
    color: var(--color-base-content);
    font-size: 13px;
    font-weight: 700;
}

.menu-panel {
    position: absolute;
    top: calc(100% + 6px);
    z-index: 50;
    padding: 0.35rem;
    border: 1px solid color-mix(in oklab, var(--color-base-content) 14%, transparent);
    border-radius: 0.75rem;
    background: var(--color-base-100);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.28);
}

.menu-heading {
    padding: 0.35rem 0.75rem;
    color: color-mix(in oklab, var(--color-base-content) 60%, transparent);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
}

.menu-divider {
    height: 1px;
    margin: 0.35rem 0;
    background: color-mix(in oklab, var(--color-base-content) 12%, transparent);
}

.menu-row {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: 0.5rem;
    text-align: left;
    cursor: pointer;
    transition: background-color 150ms ease;
}

.menu-row:hover {
    background: color-mix(in oklab, var(--color-base-content) 8%, transparent);
}

.menu-row.is-current {
    background: color-mix(in oklab, var(--color-accent) 14%, transparent);
    font-weight: 600;
}

.drawer-layer {
    position: fixed;
    inset: 0;
    z-index: 60;
}

.drawer-backdrop {
    position: absolute;
    inset: 0;
    background: rgb(0 0 0 / 0.5);
}

.drawer-panel {
    position: absolute;
    inset: 0 auto 0 0;
    display: flex;
    flex-direction: column;
    width: min(20rem, 86vw);
    background: var(--color-base-100);
    box-shadow: 8px 0 32px rgb(0 0 0 / 0.3);
}

.drawer-enter-active,
.drawer-leave-active {
    transition: opacity 200ms ease;
}

.drawer-enter-active .drawer-panel,
.drawer-leave-active .drawer-panel {
    transition: transform 200ms ease;
}

.drawer-enter-from,
.drawer-leave-to {
    opacity: 0;
}

.drawer-enter-from .drawer-panel,
.drawer-leave-to .drawer-panel {
    transform: translateX(-100%);
}

@media (prefers-reduced-motion: reduce) {
    .drawer-enter-active,
    .drawer-leave-active,
    .drawer-enter-active .drawer-panel,
    .drawer-leave-active .drawer-panel {
        transition: none;
    }
}
</style>
