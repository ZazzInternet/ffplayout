<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { cloneDeep } from 'es-toolkit/object'

import ChannelState from '@/components/channel/ChannelState.vue'
import GenericModal from '@/components/utils/GenericModal.vue'

import { authFetch } from '@/composables/authFetch'
import { usePolling } from '@/composables/usePolling'
import { useAuth } from '@/stores/auth'
import { useChannelStatus } from '@/stores/channelStatus'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'

const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const statusStore = useChannelStatus()

const showAdd = ref(false)
const draft = ref({} as Channel)
const toDelete = ref<Channel>()
const busy = ref(false)

const timezones = Intl.supportedValuesOf('timeZone')

usePolling(() => statusStore.refresh(), 10000)

function withoutId(path: string) {
    return path.replace(/\/\d+$/, '')
}

function openAdd() {
    // New channels follow the paths of the first one, in a folder of their own.
    const base = cloneDeep(configStore.channelsRaw[0] ?? configStore.channels[0] ?? ({} as Channel))
    const id = Math.max(0, ...configStore.channels.map((channel) => channel.id)) + 1

    draft.value = {
        ...base,
        id,
        name: `Channel ${id}`,
        // A new channel gets one HLS output with the playlist "stream". A master
        // playlist only exists with adaptive variants or subtitles.
        preview_url: `${window.location.protocol}//${window.location.host}/public/${id}/live/stream.m3u8`,
        public: `${withoutId(base.public ?? '')}/${id}`,
        playlists: `${withoutId(base.playlists ?? '')}/${id}`,
        storage: `${withoutId(base.storage ?? '')}/${id}`,
        timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || base.timezone || 'UTC',
    }
    showAdd.value = true
}

async function addChannel(confirmed: boolean) {
    if (!confirmed) {
        showAdd.value = false
        return
    }

    if (busy.value || !draft.value.name.trim()) return

    busy.value = true

    try {
        await authFetch<Channel>('/api/channel', {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify(draft.value),
        })

        showAdd.value = false
        await reload()
        indexStore.msgAlert('success', t('settings.channelAdded'), 2)
    } catch (cause) {
        indexStore.msgAlert('error', cause instanceof Error ? cause.message : t('config.updateChannelFailed'), 8)
    } finally {
        busy.value = false
    }
}

async function deleteChannel(confirmed: boolean) {
    const channel = toDelete.value
    toDelete.value = undefined

    if (!confirmed || !channel) return

    try {
        await authFetch(`/api/channel/${channel.id}`, {
            method: 'DELETE',
            headers: authStore.authHeader,
        })
    } catch {
        indexStore.msgAlert('error', t('config.deleteChannelFailed'), 3)
        return
    }

    await reload()
    indexStore.msgAlert('success', t('config.deleteChannelSuccess'), 2)
}

/** Reads the channels again, with the settings of the selected one. */
async function reload() {
    await configStore.configInit()
    await statusStore.refresh()
}
</script>
<template>
    <div class="w-full max-w-300">
        <div class="flex flex-wrap items-start gap-3">
            <div class="grow">
                <h1 class="page-title">{{ t('nav.channels') }}</h1>
                <p class="page-lead">{{ t('settings.channelsHelp') }}</p>
            </div>
            <button type="button" class="btn btn-accent" @click="openAdd">
                <i class="bi-plus-lg" aria-hidden="true" />
                {{ t('config.addChannel') }}
            </button>
        </div>

        <div class="data-card mt-6 overflow-x-auto">
            <table class="table">
                <thead>
                    <tr>
                        <th>{{ t('config.name') }}</th>
                        <th>{{ t('settings.state') }}</th>
                        <th>{{ t('config.timezone') }}</th>
                        <th>{{ t('config.storagePath') }}</th>
                        <th class="text-right">{{ t('settings.actions') }}</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="channel in configStore.channels" :key="channel.id">
                        <td>
                            <RouterLink
                                :to="{ name: 'player', params: { channel: channel.id } }"
                                class="font-semibold link link-hover"
                            >
                                {{ channel.name }}
                            </RouterLink>
                            <div class="text-xs text-base-content/60 tabular-nums">#{{ channel.id }}</div>
                        </td>
                        <td><ChannelState :state="statusStore.byId[channel.id]?.state" /></td>
                        <td>{{ channel.timezone }}</td>
                        <td class="max-w-64 truncate" :title="channel.storage">{{ channel.storage }}</td>
                        <td>
                            <div class="flex justify-end gap-1">
                                <RouterLink
                                    :to="{ name: 'configure-channel', params: { channel: channel.id } }"
                                    class="btn btn-sm btn-ghost"
                                >
                                    <i class="bi-sliders" aria-hidden="true" />
                                    {{ t('nav.settings') }}
                                </RouterLink>
                                <button
                                    type="button"
                                    class="btn btn-sm btn-ghost text-error"
                                    :disabled="channel.id === 1"
                                    :title="channel.id === 1 ? t('config.errorChannelDelete') : t('config.delete')"
                                    :aria-label="`${t('config.delete')}: ${channel.name}`"
                                    @click="toDelete = channel"
                                >
                                    <i class="bi-trash" aria-hidden="true" />
                                </button>
                            </div>
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>

        <GenericModal
            :show="showAdd"
            :title="t('config.addChannel')"
            :modal-action="addChannel"
            :confirm-disabled="busy || !draft.name?.trim()"
        >
            <form class="w-full sm:w-120 max-w-full" @submit.prevent="addChannel(true)">
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.name') }}</legend>
                    <input v-model="draft.name" type="text" name="name" required class="input w-full" />
                </fieldset>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.timezone') }}</legend>
                    <select v-model="draft.timezone" class="select w-full">
                        <option v-for="zone in timezones" :key="zone" :value="zone">{{ zone }}</option>
                    </select>
                </fieldset>

                <details class="mt-4">
                    <summary class="cursor-pointer text-sm font-semibold py-2">{{ t('settings.paths') }}</summary>
                    <p class="text-sm text-base-content/70 mb-1">{{ t('settings.pathsHelp') }}</p>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.previewUrl') }}</legend>
                        <input v-model="draft.preview_url" type="text" name="preview_url" class="input w-full" />
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.publicPath') }}</legend>
                        <input v-model="draft.public" type="text" name="public" class="input w-full" />
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.playlistPath') }}</legend>
                        <input v-model="draft.playlists" type="text" name="playlists" class="input w-full" />
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.storagePath') }}</legend>
                        <input v-model="draft.storage" type="text" name="storage" class="input w-full" />
                    </fieldset>
                </details>
                <button type="submit" class="hidden" />
            </form>
        </GenericModal>

        <GenericModal
            :show="toDelete !== undefined"
            :title="t('settings.deleteChannel')"
            :text="t('settings.deleteChannelText', { name: toDelete?.name ?? '' })"
            :modal-action="deleteChannel"
        />
    </div>
</template>
