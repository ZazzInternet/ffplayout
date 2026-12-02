<script setup lang="ts">
import { computed, ref, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { storeToRefs } from 'pinia'
import { isEqual } from 'es-toolkit/predicate'
import { cloneDeep } from 'es-toolkit/object'

import GenericModal from '@/components/utils/GenericModal.vue'
import SvgIcon from '@/components/utils/SvgIcon.vue'
import TimezoneSelect from '@/components/channel/TimezoneSelect.vue'
import FieldNote from '@/components/config/FieldNote.vue'

import { authFetch } from '@/composables/authFetch'
import { useUnsavedGuard } from '@/composables/useUnsavedGuard'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { useConfig } from '@/stores/config'
import { useMedia } from '@/stores/media'

const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const mediaStore = useMedia()
const indexStore = useIndex()
const { i } = storeToRefs(useConfig())

const saved = ref(true)

const channel = ref({} as Channel)
const channelOrig = ref({} as Channel)

/** The player shows the MoQ preview instead of this address while a MoQ output is on. */
const moqPreview = computed(() =>
    [configStore.playoutSaved.output, ...(configStore.playoutSaved.outputs ?? [])].some(
        (output) => output?.enabled && output.mode === 'moq',
    ),
)

useUnsavedGuard(
    () => !saved.value,
    () => t('config.leaveUnsaved'),
)

onMounted(() => {
    channel.value = cloneDeep(configStore.channels[i.value] ?? ({} as Channel))
    channelOrig.value = cloneDeep(configStore.channels[i.value] ?? ({} as Channel))
})

watch([i], () => {
    if (configStore.channels[i.value]) {
        channel.value = cloneDeep(configStore.channels[i.value] ?? ({} as Channel))
        channelOrig.value = cloneDeep(configStore.channels[i.value] ?? ({} as Channel))
        saved.value = true
    }
})

function isChanged() {
    if (isEqual(channel.value, channelOrig.value)) {
        saved.value = true
    } else {
        saved.value = false
    }
}

async function updateChannel() {
    await authFetch(`/api/channel/${channel.value.id}`, {
        method: 'PATCH',
        headers: { ...configStore.contentType, ...authStore.authHeader },
        body: JSON.stringify(channel.value),
    })
        .then(() => {
            const oldTimezone = channelOrig.value.timezone
            const currentTimezone = channel.value.timezone

            for (let i = 0; i < configStore.channels.length; i++) {
                if (configStore.channels[i]?.id === channel.value.id) {
                    configStore.channels[i] = cloneDeep(channel.value)
                    break
                }
            }

            for (let i = 0; i < configStore.channelsRaw.length; i++) {
                if (configStore.channelsRaw[i]?.id === channel.value.id) {
                    configStore.channelsRaw[i] = cloneDeep(channel.value)
                    break
                }
            }

            channel.value = cloneDeep(configStore.channels[i.value] ?? ({} as Channel))
            channelOrig.value = cloneDeep(configStore.channels[i.value] ?? ({} as Channel))

            if (oldTimezone !== currentTimezone) {
                configStore.restartInterrupts = true
                configStore.showRestartModal = true
            }

            indexStore.msgAlert('success', t('config.updateChannelSuccess'), 2)
        })
        .catch((cause: unknown) => {
            indexStore.msgAlert('error', cause instanceof Error ? cause.message : t('config.updateChannelFailed'), 8)
        })
}

async function saveChannel() {
    if (saved.value) return

    saved.value = true

    await updateChannel()
    await configStore.getPlayoutConfig()
    await configStore.getPlayoutOutputs()
    await configStore.getUserConfig()
    await mediaStore.getTree('')
}

function resetChannel() {
    channel.value = cloneDeep(configStore.channels[i.value] ?? ({} as Channel))
    saved.value = true
}
</script>
<template>
    <div v-if="channel" class="w-full max-w-200">
        <h1 class="page-title">{{ t('config.channelConf') }}</h1>
        <p class="page-lead">{{ t('settings.channelIdentityHelp') }}</p>
        <div class="w-full flex flex-col gap-1 mt-5">
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.name') }}</legend>
                <input
                    v-model="channel.name"
                    type="text"
                    name="name"
                    :placeholder="t('config.typeHere')"
                    class="input w-full focus:border-base-content/30 focus:outline-base-content/30"
                    @input="isChanged"
                    :disabled="authStore.role === 'user'"
                />
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.previewUrl') }}</legend>
                <input
                    v-model="channel.preview_url"
                    type="text"
                    name="preview_url"
                    class="input w-full focus:border-base-content/30 focus:outline-base-content/30"
                    @input="isChanged"
                    :disabled="authStore.role === 'user'"
                />
                <FieldNote v-if="moqPreview">{{ t('config.previewUrlMoq') }}</FieldNote>
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.extensions') }}</legend>
                <input
                    v-model="channel.extra_extensions"
                    type="text"
                    name="extra_extensions"
                    class="input w-full focus:border-base-content/30 focus:outline-base-content/30"
                    @input="isChanged"
                    :disabled="authStore.role === 'user'"
                />
                <FieldNote>{{ t('config.extraExtensionsHelp') }}</FieldNote>
            </fieldset>

            <template v-if="authStore.role === 'global_admin'">
                <div v-if="configStore.playout.storage.shared_storage" class="font-bold h-3 mt-3">
                    <p>
                        <SvgIcon name="warning" classes="inline mr-2" />
                        <span>{{ t('config.sharedStorage') }}</span>
                    </p>
                </div>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.publicPath') }}</legend>
                    <input
                        v-model="channel.public"
                        type="text"
                        name="public"
                        class="input w-full focus:border-base-content/30 focus:outline-base-content/30"
                        @input="isChanged"
                    />
                    <FieldNote>{{ t('config.publicPathHelp') }}</FieldNote>
                </fieldset>

                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.playlistPath') }}</legend>
                    <input
                        v-model="channel.playlists"
                        type="text"
                        name="playlists"
                        class="input w-full focus:border-base-content/30 focus:outline-base-content/30"
                        @input="isChanged"
                    />
                    <!-- The path decides how a playlist channel plays. -->
                    <FieldNote v-if="configStore.playout.processing?.mode === 'folder'">
                        {{ t('config.playlistsPathFolder') }}
                    </FieldNote>
                    <FieldNote v-else>{{ t('config.playlistsPathHelp') }}</FieldNote>
                </fieldset>

                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.storagePath') }}</legend>
                    <input
                        v-model="channel.storage"
                        type="text"
                        name="storage"
                        class="input w-full focus:border-base-content/30 focus:outline-base-content/30"
                        @input="isChanged"
                    />
                </fieldset>

                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.timezone') }}</legend>
                    <TimezoneSelect
                        v-model="channel.timezone"
                        select-class="select select-md w-full max-w-md"
                        class="max-w-md"
                        @change="isChanged"
                    />
                </fieldset>
            </template>

            <div v-if="authStore.role !== 'user'" class="my-5 flex gap-1">
                <button
                    class="btn"
                    :class="saved ? 'btn-primary' : 'btn-accent'"
                    :disabled="saved"
                    @click="saveChannel()"
                >
                    {{ t('config.save') }}
                </button>
                <button
                    v-if="!saved"
                    class="btn btn-primary text-xl"
                    :title="t('graphicsPage.resetEdits')"
                    :aria-label="t('graphicsPage.resetEdits')"
                    @click="resetChannel()"
                >
                    <i class="bi-arrow-repeat" aria-hidden="true" />
                </button>
            </div>
            <p v-if="authStore.role === 'global_admin'" class="text-sm text-base-content/70">
                <RouterLink :to="{ name: 'settings-channels' }" class="link">{{
                    t('settings.manageChannels')
                }}</RouterLink>
            </p>
        </div>
        <GenericModal
            :title="t('config.restartTile')"
            :text="t(configStore.restartInterrupts ? 'config.restartText' : 'config.reloadText')"
            :show="configStore.showRestartModal"
            :modal-action="configStore.restart"
        />
    </div>
</template>
