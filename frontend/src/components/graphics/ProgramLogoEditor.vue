<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { cloneDeep } from 'es-toolkit/object'
import { useI18n } from 'vue-i18n'
import { useGraphicSource } from '@/composables/graphicMetadata'
import GraphicSourceInfo from './GraphicSourceInfo.vue'
import LogoSizeEditor from './LogoSizeEditor.vue'
import GraphicPositionEditor from './GraphicPositionEditor.vue'
import SliderField from './SliderField.vue'
import {
    formatLogoPosition,
    formatLogoWidth,
    logoDimensions,
    logoPosition,
    parseLogoSize,
} from '@/composables/logoSize'
import { authFetch } from '@/composables/authFetch'
import { browseChannelPaths } from '@/composables/fileBrowser'
import { useConfig } from '@/stores/config'
import { useAuth } from '@/stores/auth'
import GenericModal from '@/components/utils/GenericModal.vue'
import FileBrowserModal from '@/components/utils/FileBrowserModal.vue'

const { t } = useI18n()
const config = useConfig()
const auth = useAuth()
const channel = computed(() => config.channels[config.i]?.id)
const form = ref(cloneDeep(config.playoutSaved.processing))
const { info: mediaInfo, missing: logoMissing } = useGraphicSource(
    () => channel.value,
    () => form.value.logo,
)
const readOnly = computed(() => auth.role === 'user')
const canvas = computed<[number, number]>(() => [
    config.playoutSaved.program?.width ?? config.playoutSaved.output.width,
    config.playoutSaved.program?.height ?? config.playoutSaved.output.height,
])
const sourceSize = computed<[number, number] | undefined>(() =>
    mediaInfo.value?.width && mediaInfo.value?.height ? [mediaInfo.value.width, mediaInfo.value.height] : undefined,
)
// The preview shows what the engine will render for the stored size and position values.
const logoSize = computed(() =>
    sourceSize.value ? logoDimensions(form.value.logo_scale, sourceSize.value, canvas.value) : undefined,
)
const logoPixels = computed(() =>
    logoSize.value ? logoPosition(form.value.logo_position, canvas.value, logoSize.value) : undefined,
)
const previewable = computed(() => canvas.value[0] > 0 && canvas.value[1] > 0 && !!form.value.logo.trim())

/** Dragging, anchors and the size slider write values in the engine's own `logo_scale` / `logo_position` syntax. */
function layout(change: { position?: [number, number]; size?: [number, number] }) {
    if (!sourceSize.value) return
    // An expression the preview cannot read is replaced as soon as the logo is resized.
    let size = logoSize.value ?? sourceSize.value
    if (change.size) {
        form.value.logo_scale = formatLogoWidth(change.size[0], canvas.value, parseLogoSize(form.value.logo_scale).mode)
        size = logoDimensions(form.value.logo_scale, sourceSize.value, canvas.value) ?? size
    }
    let position = change.position ?? logoPixels.value
    if (change.size && change.position) {
        // The engine rounds sizes itself; keep the distance to the nearer edge (or the centring) exact.
        const [requested, actual] = [change.size, size]
        position = change.position.map((value, axis) => {
            const free = canvas.value[axis] - requested[axis]
            if (value * 2 < free) return value
            if (value * 2 === free) return Math.round((canvas.value[axis] - actual[axis]) / 2)
            return canvas.value[axis] - actual[axis] - (free - value)
        }) as [number, number]
    }
    if (position) form.value.logo_position = formatLogoPosition(position, canvas.value, size)
}

const browsing = ref(false)
const busy = ref(false)
const loaded = ref(false)
const error = ref('')
const saved = ref(false)
let generation = 0
watch(
    channel,
    async (id, _, onCleanup) => {
        generation++
        const version = generation
        const controller = new AbortController()
        onCleanup(() => controller.abort())
        browsing.value = false
        error.value = ''
        saved.value = false
        loaded.value = false
        busy.value = true
        try {
            const actual = await authFetch<PlayoutConfigExt>(`/api/playout/config/${id}`, { signal: controller.signal })
            if (!controller.signal.aborted && version === generation) {
                form.value = cloneDeep(actual.processing)
                loaded.value = true
            }
        } catch (reason) {
            if (!controller.signal.aborted && version === generation)
                error.value = reason instanceof Error ? reason.message : String(reason)
        } finally {
            if (!controller.signal.aborted && version === generation) busy.value = false
        }
    },
    { immediate: true },
)

function load(path: string, initial: boolean, signal: AbortSignal) {
    return browseChannelPaths(channel.value!, path, initial, signal)
}

async function save() {
    if (!loaded.value || busy.value) return
    const version = generation
    const id = channel.value
    busy.value = true
    error.value = ''
    saved.value = false
    try {
        const result = await authFetch<{ requires_restart: boolean }>(`/api/playout/config/${id}?scope=logo`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ ...config.playoutSaved, processing: form.value }),
        })
        if (version !== generation) return
        const actual = await authFetch<PlayoutConfigExt>(`/api/playout/config/${id}`)
        if (version !== generation) return
        const keys = ['add_logo', 'logo', 'logo_scale', 'logo_opacity', 'logo_position', 'logo_high_quality'] as const
        for (const key of keys) {
            Object.assign(config.playoutSaved.processing, { [key]: actual.processing[key] })
            Object.assign(config.playout.processing, { [key]: actual.processing[key] })
        }
        form.value = cloneDeep(actual.processing)
        saved.value = true
        if (result.requires_restart) {
            const status = await authFetch<string>(`/api/control/${id}/process`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ command: 'status' }),
            })
            if (version === generation && status === 'active') config.showRestartModal = true
        }
    } catch (reason) {
        if (version === generation) error.value = reason instanceof Error ? reason.message : String(reason)
    } finally {
        if (version === generation) busy.value = false
    }
}
onBeforeUnmount(() => {
    generation++
    config.showRestartModal = false
})
</script>

<template>
    <form class="max-w-3xl mx-auto" @submit.prevent="save">
        <p class="mb-4">{{ t('graphicsPage.logoHelp') }}</p>
        <p v-if="error" role="alert" class="text-error">{{ error }}</p>
        <p v-if="saved" role="status" class="text-success">{{ t('config.updatePlayoutSuccess') }}</p>
        <p v-if="readOnly" class="mb-3 text-sm text-base-content/70">
            <i class="bi-lock" aria-hidden="true" /> {{ t('graphicsPage.logoAdminsOnly') }}
        </p>
        <fieldset :disabled="busy || !loaded || readOnly" class="grid gap-4">
            <label class="flex gap-2 items-center"
                ><input v-model="form.add_logo" type="checkbox" class="toggle" />{{
                    t('graphicsPage.enableLogo')
                }}</label
            >
            <!-- The logo settings are kept while it is off, but not shown. -->
            <p v-if="!form.add_logo" class="text-sm text-base-content/70">{{ t('graphicsPage.logoOffHelp') }}</p>
            <template v-else>
                <label class="fieldset"
                    ><span>{{ t('graphicsEditor.source') }}</span>
                    <span class="join w-full"
                        ><input v-model="form.logo" class="input input-sm join-item w-full" /><button
                            type="button"
                            class="btn btn-sm btn-primary join-item"
                            :aria-label="t('fileBrowser.title')"
                            @click="browsing = true"
                        >
                            <i class="bi-folder2-open" aria-hidden="true" />{{ t('graphicsEditor.browse') }}
                        </button></span
                    >
                    <GraphicSourceInfo :info="mediaInfo" />
                    <span v-if="logoMissing" class="text-xs text-warning" role="alert">
                        <i class="bi-exclamation-triangle-fill" aria-hidden="true" />
                        {{ t('graphicsPage.logoMissing') }}
                    </span>
                    <span class="text-xs">{{ t('config.processingLogoPath') }}</span>
                </label>
                <GraphicPositionEditor
                    v-if="previewable && channel"
                    :channel="channel"
                    :source="form.logo"
                    :canvas="canvas"
                    :position="logoPixels ?? [0, 0]"
                    :size="logoSize"
                    :source-size="sourceSize"
                    :opacity="form.logo_opacity"
                    contain
                    @layout="layout"
                />
                <p v-if="previewable && logoSize && !logoPixels" role="status" class="text-xs text-warning">
                    {{ t('graphicsPage.logoPositionUnknown') }}
                </p>
                <p v-if="previewable && sourceSize && !logoSize" role="status" class="text-xs text-warning">
                    {{ t('graphicsPage.logoSizeUnknown') }}
                </p>
                <SliderField v-model="form.logo_opacity" :label="t('graphicsEditor.opacityPercent')" percent />
                <details class="border-t border-base-content/20 pt-2">
                    <summary class="cursor-pointer text-sm font-semibold">
                        <i class="bi-gear" aria-hidden="true" /> {{ t('graphicsEditor.advanced') }}
                    </summary>
                    <div class="grid gap-4 mt-2">
                        <LogoSizeEditor v-model="form.logo_scale" />
                        <label class="fieldset"
                            ><span>{{ t('graphicsPage.logoPositionRaw') }}</span
                            ><input v-model="form.logo_position" class="input input-sm w-full font-mono" /><span
                                class="text-xs"
                                >{{ t('graphicsPage.logoPositionHelp') }}</span
                            ></label
                        >
                        <div class="fieldset">
                            <label class="flex gap-2 items-center">
                                <input v-model="form.logo_high_quality" type="checkbox" class="toggle toggle-sm" />
                                {{ t('graphicsPage.highQuality') }}
                            </label>
                            <p class="text-xs">{{ t('graphicsPage.qualityHelp') }}</p>
                        </div>
                    </div>
                </details>
            </template>
            <button class="btn btn-sm btn-primary w-fit" type="submit">{{ t('config.save') }}</button>
        </fieldset>
        <GenericModal
            :title="t('config.restartTile')"
            :text="t('config.restartText')"
            :show="config.showRestartModal"
            :modal-action="config.restart"
        />
        <FileBrowserModal
            :show="browsing"
            :initial-path="form.logo"
            :load="load"
            path-format="relative"
            :extensions="[
                'png',
                'jpg',
                'jpeg',
                'webp',
                'bmp',
                'gif',
                'tif',
                'tiff',
                'avif',
                'ico',
                'mov',
                'mp4',
                'mkv',
                'webm',
                'avi',
            ]"
            @select="form.logo = $event"
            @close="browsing = false"
        />
    </form>
</template>
