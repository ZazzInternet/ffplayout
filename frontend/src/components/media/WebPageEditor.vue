<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { cloneDeep } from 'es-toolkit/object'

import GenericModal from '@/components/utils/GenericModal.vue'
import WebPageTestResult from '@/components/media/WebPageTestResult.vue'

import { WEB_STEP_ACTIONS, WEB_STEP_FIELDS, newWebPage, newWebStep, webSource } from '@/composables/webPages'
import { useIndex } from '@/stores/index'
import { useWebPages } from '@/stores/webPages'

const props = defineProps<{
    show: boolean
    /** The page to edit; `undefined` creates a new one. */
    page?: WebPage
    channel: number
}>()

const emit = defineEmits<{
    close: []
}>()

const { t } = useI18n()
const indexStore = useIndex()
const webPages = useWebPages()

const form = ref<WebPage>(newWebPage())
const saving = ref(false)
const testing = ref(false)
const testResult = ref<WebPageTest>()

const isNew = computed(() => !form.value.id)

watch(
    () => props.show,
    (show) => {
        if (!show) return

        form.value = props.page ? cloneDeep(props.page) : newWebPage()
        testResult.value = undefined
    },
    { immediate: true },
)

function errorMessage(error: unknown) {
    return error instanceof Error ? error.message : String(error)
}

function moveStep(index: number, offset: number) {
    const steps = form.value.steps
    const target = index + offset
    const step = steps[index]

    if (!step || target < 0 || target >= steps.length) return

    steps.splice(index, 1)
    steps.splice(target, 0, step)
}

function valuePlaceholder(action: WebStepAction) {
    switch (action) {
        case 'press':
            return t('web.valuePress')
        case 'goto':
            return 'https://'
        case 'script':
            return 'JavaScript'
        default:
            return t('web.valueType')
    }
}

async function save() {
    if (saving.value) return

    saving.value = true

    try {
        form.value = cloneDeep(await webPages.save(props.channel, form.value))
        indexStore.msgAlert('success', t('web.saved'), 2)
        emit('close')
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 4)
    } finally {
        saving.value = false
    }
}

/** Fullscreen waits for its element when it has one; the time is the limit of that wait. */
function usesSeconds(step: WebStep) {
    return WEB_STEP_FIELDS[step.action].seconds || (step.action === 'fullscreen' && Boolean(step.selector.trim()))
}

/** A pause for "wait", the longest wait for the element otherwise; 0 is the default. */
function secondsLabel(step: WebStep) {
    return t(step.action === 'wait' ? 'web.secondsPause' : 'web.secondsMaxWait')
}

async function test() {
    if (testing.value) return

    testing.value = true
    testResult.value = undefined

    try {
        // The form is tested as it is, including unsaved changes.
        testResult.value = await webPages.test(props.channel, form.value)
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 4)
    } finally {
        testing.value = false
    }
}

function close() {
    if (!saving.value) emit('close')
}
</script>

<template>
    <GenericModal
        :show="show"
        :title="isNew ? t('web.newPage') : t('web.editPage', { name: page?.name ?? '' })"
        :hide-buttons="true"
        :modal-action="close"
    >
        <form class="w-[min(64rem,85vw)]" @submit.prevent="save">
            <p class="text-sm text-base-content/70">{{ t('web.help') }}</p>

            <div class="mt-3 grid gap-x-4 sm:grid-cols-2">
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('web.name') }}</span>
                    <input v-model="form.name" type="text" class="input input-sm w-full" maxlength="255" required />
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('web.url') }}</span>
                    <input v-model="form.url" type="url" class="input input-sm w-full" required />
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('web.zoom') }}</span>
                    <input
                        v-model.number="form.zoom"
                        type="number"
                        min="0.25"
                        max="4"
                        step="0.05"
                        class="input input-sm w-full"
                        required
                    />
                    <span class="label text-wrap">{{ t('web.zoomHelp') }}</span>
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('web.preroll') }}</span>
                    <input
                        v-model.number="form.preroll"
                        type="number"
                        min="5"
                        max="300"
                        step="1"
                        class="input input-sm w-full"
                        required
                    />
                    <span class="label text-wrap">{{ t('web.prerollHelp') }}</span>
                </label>
            </div>

            <label class="fieldset-label mt-3 text-base-content">
                <input v-model="form.audio" type="checkbox" class="checkbox checkbox-sm" />
                {{ t('web.audio') }}
            </label>
            <p v-if="form.audio" class="text-xs text-base-content/70">{{ t('web.audioNeedsPulse') }}</p>

            <h4 class="mt-6 font-bold">{{ t('web.steps') }}</h4>
            <p class="mt-1 text-sm text-base-content/70">{{ t('web.stepsHelp') }}</p>

            <ol class="list-none">
                <li
                    v-for="(step, index) in form.steps"
                    :key="index"
                    class="mt-3 rounded-box border p-3"
                    :class="testResult?.failed_step === index + 1 ? 'border-error' : 'border-base-content/20'"
                >
                    <div class="grid items-end gap-2 md:grid-cols-[2rem_11rem_1fr_1fr_6rem]">
                        <div class="pb-2 text-center font-bold text-base-content/60">{{ index + 1 }}</div>
                        <label class="fieldset py-0">
                            <span class="fieldset-legend">{{ t('web.action') }}</span>
                            <select v-model="step.action" class="select select-sm w-full">
                                <option v-for="action in WEB_STEP_ACTIONS" :key="action" :value="action">
                                    {{ t(`web.actions.${action}`) }}
                                </option>
                            </select>
                        </label>
                        <label class="fieldset py-0" :class="!WEB_STEP_FIELDS[step.action].selector && 'invisible'">
                            <span class="fieldset-legend">{{ t('web.selector') }}</span>
                            <input
                                v-model="step.selector"
                                type="text"
                                class="input input-sm w-full font-mono"
                                :placeholder="t('web.selectorPlaceholder')"
                                :disabled="!WEB_STEP_FIELDS[step.action].selector"
                            />
                        </label>
                        <label class="fieldset py-0" :class="!WEB_STEP_FIELDS[step.action].value && 'invisible'">
                            <span class="fieldset-legend">{{ t('web.value') }}</span>
                            <input
                                v-model="step.value"
                                :type="step.secret ? 'password' : 'text'"
                                autocomplete="off"
                                class="input input-sm w-full"
                                :placeholder="valuePlaceholder(step.action)"
                                :disabled="!WEB_STEP_FIELDS[step.action].value"
                            />
                        </label>
                        <label class="fieldset py-0" :class="!usesSeconds(step) && 'invisible'">
                            <span class="fieldset-legend">{{ secondsLabel(step) }}</span>
                            <input
                                v-model.number="step.seconds"
                                type="number"
                                min="0"
                                max="300"
                                step="0.5"
                                class="input input-sm w-full"
                                :disabled="!usesSeconds(step)"
                            />
                        </label>
                    </div>
                    <div class="mt-2 flex flex-wrap items-center gap-4 md:ps-10">
                        <label class="fieldset-label text-base-content">
                            <input v-model="step.optional" type="checkbox" class="checkbox checkbox-sm" />
                            {{ t('web.optional') }}
                        </label>
                        <!-- Only typed text, such as a password, is hidden in the form and the logs. -->
                        <label v-if="step.action === 'type'" class="fieldset-label text-base-content">
                            <input v-model="step.secret" type="checkbox" class="checkbox checkbox-sm" />
                            {{ t('web.secret') }}
                        </label>
                        <div class="join ms-auto">
                            <button
                                type="button"
                                class="btn btn-sm join-item"
                                :title="t('web.moveUp')"
                                :aria-label="t('web.moveUp')"
                                :disabled="index === 0"
                                @click="moveStep(index, -1)"
                            >
                                <i class="bi-arrow-up" aria-hidden="true" />
                            </button>
                            <button
                                type="button"
                                class="btn btn-sm join-item"
                                :title="t('web.moveDown')"
                                :aria-label="t('web.moveDown')"
                                :disabled="index === form.steps.length - 1"
                                @click="moveStep(index, 1)"
                            >
                                <i class="bi-arrow-down" aria-hidden="true" />
                            </button>
                            <button
                                type="button"
                                class="btn btn-sm join-item"
                                :title="t('web.removeStep')"
                                :aria-label="t('web.removeStep')"
                                @click="form.steps.splice(index, 1)"
                            >
                                <i class="bi-trash" aria-hidden="true" />
                            </button>
                        </div>
                    </div>
                </li>
            </ol>

            <button type="button" class="btn btn-sm mt-3" @click="form.steps.push(newWebStep())">
                <i class="bi-plus-lg" aria-hidden="true" />
                {{ t('web.addStep') }}
            </button>

            <WebPageTestResult v-if="testResult" class="mt-6" :result="testResult" :name="form.name" />

            <div
                class="sticky -bottom-5 -mx-5 -mb-5 mt-6 flex flex-wrap items-center gap-2 rounded-b-md border-t border-base-content/20 bg-base-100 px-5 pt-3 pb-5"
            >
                <button class="btn btn-sm" type="button" :disabled="testing" @click="test">
                    <span v-if="testing" class="loading loading-spinner loading-xs" />
                    <i v-else class="bi-play-fill" aria-hidden="true" />
                    {{ testing ? t('web.testing') : t('web.test') }}
                </button>
                <span v-if="!testResult && !testing" class="text-xs text-base-content/60">
                    {{ t('web.testDuration', { seconds: form.preroll }) }}
                </span>
                <span v-if="!isNew" class="text-sm text-base-content/60">
                    {{ t('web.playlistSource') }}: <code>{{ webSource(form.id) }}</code>
                </span>
                <div class="ms-auto flex gap-2">
                    <button class="btn btn-sm" type="button" :disabled="saving" @click="close">
                        {{ t('cancel') }}
                    </button>
                    <button class="btn btn-sm btn-primary" type="submit" :disabled="saving">
                        <span v-if="saving" class="loading loading-spinner loading-xs" />
                        {{ t('config.save') }}
                    </button>
                </div>
            </div>
        </form>
    </GenericModal>
</template>
