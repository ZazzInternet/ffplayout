<script setup lang="ts">
import { computed, ref, nextTick, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { storeToRefs } from 'pinia'
import { useHead } from '@unhead/vue'

import GenericModal from '@/components/utils/GenericModal.vue'
import InlineEdit from '@/components/utils/InlineEdit.vue'
import SegmentedField from '@/components/graphics/SegmentedField.vue'
import SliderField from '@/components/graphics/SliderField.vue'
import StepperField from '@/components/graphics/StepperField.vue'
import TextPositionEditor from '@/components/graphics/TextPositionEditor.vue'

import { authFetch } from '@/composables/authFetch'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { useConfig } from '@/stores/config'

const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const { i } = storeToRefs(useConfig())

useHead({
    title: computed(() => `${t('graphicsPage.title')} · ${t('graphicsPage.tabs.graphics-text')}`),
})

interface PresetName {
    name: string
    value: number
}

const defaultForm = (): TextPreset => ({
    id: 0,
    channel_id: configStore.channels[configStore.i]?.id ?? 1,
    persistent: false,
    name: '',
    text: '',
    use_filename: false,
    font_family: 'DejaVu Sans',
    font_weight: 'normal',
    filename_regex: '^.+[/\\\\](.*)(.mp4|.mkv|.webm)$',
    position_x: 'center',
    position_y: 'end:72',
    font_size: 24,
    line_spacing: 4,
    text_color: '#ffffff',
    text_opacity: 1,
    background_enabled: true,
    background_color: '#000000',
    background_opacity: 0.8,
    background_padding: 4,
    opacity: 1,
    scroll_direction: 'none',
    scroll_speed: 100,
    scroll_repeat: -1,
    fade_in_seconds: 0,
    fade_out_seconds: 0,
})
const form = ref<TextPreset>(defaultForm())
/** The preset as stored, to tell whether the form has unsaved changes. */
const loaded = ref(JSON.stringify(form.value))
const presetDirty = computed(() => Boolean(selected.value) && JSON.stringify(form.value) !== loaded.value)

function load(preset: TextPreset) {
    form.value = preset
    loaded.value = JSON.stringify(preset)
}

/** A horizontal scroll moves the text across, so its X position is not used. */
const scrollsSideways = computed(() => form.value.scroll_direction !== 'none')
const canvas = computed<[number, number]>(() => [
    configStore.playoutSaved.program?.width ?? configStore.playoutSaved.output.width,
    configStore.playoutSaved.program?.height ?? configStore.playoutSaved.output.height,
])
const scrollOptions = computed(() => [
    { value: 'none' as const, label: t('message.scrollNone'), icon: 'bi-pause' },
    { value: 'right_to_left' as const, label: t('message.scrollRightToLeft'), icon: 'bi-arrow-left' },
    { value: 'left_to_right' as const, label: t('message.scrollLeftToRight'), icon: 'bi-arrow-right' },
])
// The backend stores extra passes: -1 scrolls forever, 0 once, N means N + 1 passes in total.
const repeatMode = computed(() =>
    form.value.scroll_repeat < 0 ? 'forever' : form.value.scroll_repeat === 0 ? 'once' : 'count',
)
const repeatOptions = computed(() => [
    { value: 'forever' as const, label: t('graphicsEditor.forever'), icon: 'bi-infinity' },
    { value: 'once' as const, label: t('graphicsEditor.once'), icon: 'bi-1-circle' },
    { value: 'count' as const, label: t('graphicsEditor.times'), icon: 'bi-arrow-repeat' },
])

function setRepeatMode(mode: 'forever' | 'once' | 'count') {
    form.value.scroll_repeat = mode === 'forever' ? -1 : mode === 'once' ? 0 : 1
}

const showCreateModal = ref(false)
const showDeleteModal = ref(false)
const selected = ref<string | null>(null)
const newPresetName = ref('')
const presets = ref([] as PresetName[])
const fontFamilies = ref<string[]>([])

onMounted(() => {
    getPreset(-1)
    getFontFamilies()
})

watch([i], () => {
    nextTick(() => {
        getPreset(-1)
    })
})

async function getPreset(index: number) {
    authFetch<TextPreset[]>(`/api/presets/${configStore.channels[configStore.i]?.id}`, {
        method: 'GET',
        headers: authStore.authHeader,
    }).then((data) => {
        if (index === -1) {
            presets.value = [{ value: -1, name: '' }]

            for (let i = 0; i < data.length; i++) {
                const elem = data[i]
                presets.value.push({ value: i, name: elem.name })
            }

            const persistentPreset = data.find((preset) => preset.persistent)

            if (persistentPreset) {
                selected.value = persistentPreset.name
                load(persistentPreset)
            } else {
                selected.value = null
                load(defaultForm())
            }
        } else if (data[index]) {
            load(data[index])
        }
    })
}

async function getFontFamilies() {
    const response = await authFetch<string[]>('/api/text/fonts', {
        method: 'GET',
        headers: authStore.authHeader,
    })
    fontFamilies.value = response
}

function onChange(event: Event) {
    const select = event.target as HTMLSelectElement
    selected.value = select.value || null

    if (select.selectedIndex === 0) {
        load(defaultForm())
        return
    }

    getPreset(select.selectedIndex - 1)
}

async function savePreset() {
    if (selected.value) {
        try {
            await authFetch<TextPreset>(`/api/presets/${configStore.channels[configStore.i]?.id}/${form.value.id}`, {
                method: 'PUT',
                headers: { ...configStore.contentType, ...authStore.authHeader },
                body: JSON.stringify(form.value),
            })

            loaded.value = JSON.stringify(form.value)
            indexStore.msgAlert('success', t('message.saveDone'), 2)
        } catch {
            indexStore.msgAlert('error', t('message.saveFailed'), 2)
        }
    }
}

/** Renames the selected preset; its other values stay as stored. */
async function renamePreset(name: string) {
    if (!selected.value || presets.value.some((item) => item.name === name)) {
        indexStore.msgAlert('error', t('message.nameTaken'), 3)
        return
    }

    const stored = { ...(JSON.parse(loaded.value) as TextPreset), name }

    try {
        await authFetch<TextPreset>(`/api/presets/${configStore.channels[configStore.i]?.id}/${stored.id}`, {
            method: 'PUT',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify(stored),
        })

        const entry = presets.value.find((item) => item.name === selected.value)

        if (entry) entry.name = name
        selected.value = name
        form.value.name = name
        loaded.value = JSON.stringify(stored)
        indexStore.msgAlert('success', t('message.saveDone'), 2)
    } catch {
        indexStore.msgAlert('error', t('message.saveFailed'), 2)
    }
}

/** Takes the text off air; it does not come back after a restart either. */
async function clearText() {
    try {
        await authFetch<void>(`/api/control/${configStore.channels[configStore.i]?.id}/text`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ ...form.value, text: '', use_filename: false, persistent: false }),
        })

        form.value.persistent = false
        indexStore.msgAlert('success', t('message.clearDone'), 2)
    } catch {
        indexStore.msgAlert('error', t('message.sendFailed'), 2)
    }
}

async function createNewPreset(create: boolean) {
    showCreateModal.value = false

    if (create) {
        const preset = {
            ...form.value,
            name: newPresetName.value,
            channel_id: configStore.channels[configStore.i]?.id,
        }

        try {
            await authFetch<TextPreset>(`/api/presets/${configStore.channels[configStore.i]?.id}/`, {
                method: 'POST',
                headers: { ...configStore.contentType, ...authStore.authHeader },
                body: JSON.stringify(preset),
            })

            indexStore.msgAlert('success', t('message.saveDone'), 2)
            getPreset(-1)
        } catch {
            indexStore.msgAlert('error', t('message.saveFailed'), 2)
        }
    }

    newPresetName.value = ''
}

async function deletePreset(del: boolean) {
    showDeleteModal.value = false

    if (del && selected.value && selected.value !== '') {
        await authFetch(`/api/presets/${configStore.channels[configStore.i]?.id}/${form.value.id}`, {
            method: 'DELETE',
            headers: authStore.authHeader,
        })

        getPreset(-1)
    }
}

async function submitMessage() {
    try {
        await authFetch<void>(`/api/control/${configStore.channels[configStore.i]?.id}/text`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify(form.value),
        })

        indexStore.msgAlert('success', t('message.sendDone'), 2)
    } catch {
        indexStore.msgAlert('error', t('message.sendFailed'), 2)
    }
}
</script>
<template>
    <div>
        <div class="flex flex-col items-center pt-10 px-8">
            <div class="mt-2 w-full max-w-4xl">
                <!-- Presets keep a look and a text to send again later. -->
                <div class="flex flex-wrap items-center gap-2">
                    <div class="grow xs:max-w-72">
                        <select
                            v-model="selected"
                            class="select select-sm w-full"
                            :aria-label="t('message.preset')"
                            @change="onChange($event)"
                        >
                            <option v-for="item in presets" :key="item.name" :value="item.name || null">
                                {{ item.name || t('message.noPreset') }}
                            </option>
                        </select>
                    </div>
                    <InlineEdit
                        v-if="selected"
                        :value="selected"
                        :label="t('message.renamePreset')"
                        class="max-w-48"
                        @save="renamePreset"
                    />
                    <span v-if="presetDirty" class="badge badge-warning badge-sm">{{
                        t('message.presetChanged')
                    }}</span>
                    <button
                        type="button"
                        class="btn btn-sm"
                        :class="presetDirty ? 'btn-warning' : 'btn-outline'"
                        :disabled="!selected || !presetDirty"
                        :title="selected ? undefined : t('message.savePresetNeedsOne')"
                        @click="savePreset()"
                    >
                        <i class="bi-cloud-upload" aria-hidden="true" />
                        {{ t('message.savePreset') }}
                    </button>
                    <button type="button" class="btn btn-sm btn-outline" @click="showCreateModal = true">
                        <i class="bi-file-plus" aria-hidden="true" />
                        {{ t('message.newPreset') }}
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm btn-ghost"
                        :class="selected && 'text-error'"
                        :disabled="!selected"
                        @click="showDeleteModal = true"
                    >
                        <i class="bi-trash" aria-hidden="true" />
                        {{ t('message.delPreset') }}
                    </button>
                </div>

                <form class="my-6 w-full" @submit.prevent="submitMessage">
                    <!-- With the clip name as text, the regex takes the place of the message. -->
                    <fieldset v-if="form.use_filename" class="fieldset">
                        <legend class="fieldset-legend">{{ t('message.filenameRegex') }}</legend>
                        <input v-model="form.filename_regex" type="text" class="input input-sm w-full font-mono" />
                        <p class="fieldset-label whitespace-normal">{{ t('message.filenameRegexHelp') }}</p>
                    </fieldset>
                    <textarea
                        v-else
                        v-model="form.text"
                        class="textarea w-full"
                        rows="6"
                        :aria-label="t('message.placeholder')"
                        :placeholder="t('message.placeholder')"
                    />

                    <div class="mt-2 grid md:grid-cols-[minmax(0,1fr)_160px_auto_auto] gap-4">
                        <fieldset class="fieldset">
                            <legend class="fieldset-legend">{{ t('message.font') }}</legend>
                            <select v-model="form.font_family" class="select select-sm w-full">
                                <option
                                    v-if="form.font_family && !fontFamilies.includes(form.font_family)"
                                    :value="form.font_family"
                                >
                                    {{ form.font_family }}
                                </option>
                                <option v-for="family in fontFamilies" :key="family" :value="family">
                                    {{ family }}
                                </option>
                            </select>
                        </fieldset>
                        <fieldset class="fieldset">
                            <legend class="fieldset-legend">{{ t('message.weight') }}</legend>
                            <select v-model="form.font_weight" class="select select-sm w-full">
                                <option value="normal">{{ t('message.weightNormal') }}</option>
                                <option value="semibold">{{ t('message.weightSemibold') }}</option>
                                <option value="bold">{{ t('message.weightBold') }}</option>
                            </select>
                        </fieldset>
                        <fieldset class="fieldset rounded-box">
                            <label class="fieldset-label text-base-content">
                                <input v-model="form.use_filename" type="checkbox" class="checkbox" />
                                {{ t('message.useFilename') }}
                            </label>
                        </fieldset>
                        <fieldset class="fieldset rounded-box">
                            <label
                                class="fieldset-label text-base-content"
                                :title="form.id <= 0 ? t('message.persistentNeedsPreset') : t('message.persistentHelp')"
                            >
                                <input
                                    v-model="form.persistent"
                                    type="checkbox"
                                    class="checkbox"
                                    :disabled="form.id <= 0"
                                />
                                {{ t('message.persistent') }}
                            </label>
                        </fieldset>
                    </div>
                    <p class="mt-1 text-xs text-base-content/70">
                        {{ form.id <= 0 ? t('message.persistentNeedsPreset') : t('message.persistentHelp') }}
                    </p>

                    <div class="mt-4 grid lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)] gap-6">
                        <TextPositionEditor
                            v-if="canvas[0] > 0 && canvas[1] > 0"
                            v-model:x="form.position_x"
                            v-model:y="form.position_y"
                            :preset="form"
                            :canvas="canvas"
                        />
                        <div class="grid gap-2 content-start min-w-0">
                            <SliderField
                                v-model="form.font_size"
                                :label="t('message.size')"
                                :min="8"
                                :max="200"
                                :hard-max="null"
                                unit="px"
                            />
                            <SliderField
                                v-model="form.line_spacing"
                                :label="t('message.spacing')"
                                :min="0"
                                :max="60"
                                :hard-max="null"
                                unit="px"
                            />
                            <div class="grid grid-cols-[5rem_minmax(0,1fr)] gap-3 items-end">
                                <fieldset class="fieldset">
                                    <legend class="fieldset-legend">{{ t('message.fontColor') }}</legend>
                                    <input
                                        v-model="form.text_color"
                                        type="color"
                                        class="input input-sm w-full cursor-pointer"
                                    />
                                </fieldset>
                                <SliderField v-model="form.text_opacity" :label="t('message.fontAlpha')" percent />
                            </div>
                            <label class="flex items-center gap-2 mt-2">
                                <input v-model="form.background_enabled" type="checkbox" class="toggle toggle-sm" />
                                {{ t('message.showBox') }}
                            </label>
                            <template v-if="form.background_enabled">
                                <div class="grid grid-cols-[5rem_minmax(0,1fr)] gap-3 items-end">
                                    <fieldset class="fieldset">
                                        <legend class="fieldset-legend">{{ t('message.boxColor') }}</legend>
                                        <input
                                            v-model="form.background_color"
                                            type="color"
                                            class="input input-sm w-full cursor-pointer"
                                        />
                                    </fieldset>
                                    <SliderField
                                        v-model="form.background_opacity"
                                        :label="t('message.boxAlpha')"
                                        percent
                                    />
                                </div>
                                <SliderField
                                    v-model="form.background_padding"
                                    :label="t('message.boxPadding')"
                                    :min="0"
                                    :max="60"
                                    :hard-max="null"
                                    unit="px"
                                />
                            </template>
                            <SliderField v-model="form.opacity" :label="t('message.overallAlpha')" percent />
                        </div>
                    </div>

                    <div class="grid md:grid-cols-2 gap-x-6 gap-y-2 mt-4">
                        <SegmentedField
                            v-model="form.scroll_direction"
                            :label="t('message.scrolling')"
                            :options="scrollOptions"
                        />
                        <div v-if="form.scroll_direction !== 'none'" class="min-w-0">
                            <SegmentedField
                                :model-value="repeatMode"
                                :label="t('message.repeat')"
                                :options="repeatOptions"
                                @update:model-value="setRepeatMode"
                            />
                            <StepperField
                                v-if="repeatMode === 'count'"
                                class="mt-1"
                                :model-value="form.scroll_repeat + 1"
                                :label="`${t('message.repeat')}: ${t('graphicsEditor.count')}`"
                                hide-label
                                :min="2"
                                :max="2147483647"
                                @update:model-value="form.scroll_repeat = $event - 1"
                            />
                        </div>
                        <SliderField
                            v-if="form.scroll_direction !== 'none'"
                            v-model="form.scroll_speed"
                            class="md:col-span-2"
                            :label="t('message.speed')"
                            :min="10"
                            :max="1000"
                            :hard-max="null"
                            :step="10"
                            unit="px/s"
                        />
                        <SliderField
                            v-model="form.fade_in_seconds"
                            :label="t('message.fadeIn')"
                            :min="0"
                            :max="10"
                            :hard-max="null"
                            :step="0.1"
                            unit="s"
                        />
                        <SliderField
                            v-model="form.fade_out_seconds"
                            :label="t('message.fadeOut')"
                            :min="0"
                            :max="10"
                            :hard-max="null"
                            :step="0.1"
                            unit="s"
                        />
                    </div>

                    <details class="mt-4 border-t border-base-content/20 pt-2">
                        <summary class="cursor-pointer text-sm font-semibold">
                            <i class="bi-gear" aria-hidden="true" /> {{ t('graphicsEditor.advanced') }}
                        </summary>
                        <div class="grid xs:grid-cols-2 gap-4 mt-2">
                            <fieldset class="fieldset" :disabled="scrollsSideways">
                                <legend class="fieldset-legend">{{ t('message.xAxis') }}</legend>
                                <input
                                    v-model="form.position_x"
                                    type="text"
                                    name="x"
                                    class="input input-sm w-full font-mono"
                                />
                                <p v-if="scrollsSideways" class="fieldset-label whitespace-normal">
                                    {{ t('message.xWhileScrolling') }}
                                </p>
                            </fieldset>
                            <fieldset class="fieldset">
                                <legend class="fieldset-legend">{{ t('message.yAxis') }}</legend>
                                <input
                                    v-model="form.position_y"
                                    type="text"
                                    name="y"
                                    class="input input-sm w-full font-mono"
                                />
                            </fieldset>
                        </div>
                        <p class="text-xs text-base-content/70 mt-1">{{ t('message.positionSyntax') }}</p>
                    </details>

                    <div class="mt-5 flex flex-wrap gap-2">
                        <button class="btn btn-primary send-btn" type="submit">
                            <i class="bi-broadcast" aria-hidden="true" />
                            {{ t('message.send') }}
                        </button>
                        <button type="button" class="btn btn-outline" @click="clearText">
                            <i class="bi-x-circle" aria-hidden="true" />
                            {{ t('message.clear') }}
                        </button>
                    </div>
                </form>
            </div>
        </div>

        <GenericModal :show="showCreateModal" :title="t('message.newPreset')" :modal-action="createNewPreset">
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('message.name') }}</legend>
                <input
                    v-model="newPresetName"
                    type="text"
                    name="preset_name"
                    class="input input-sm w-full"
                    :placeholder="t('message.presetNamePlaceholder')"
                    required
                />
                <p class="fieldset-label whitespace-normal">{{ t('message.newPresetHelp') }}</p>
            </fieldset>
        </GenericModal>

        <GenericModal
            :show="showDeleteModal"
            :title="t('message.delPreset')"
            :text="`${t('message.delText')}: ${selected}?`"
            :confirm-label="t('message.delPreset')"
            variant="danger"
            :modal-action="deletePreset"
        />
    </div>
</template>
