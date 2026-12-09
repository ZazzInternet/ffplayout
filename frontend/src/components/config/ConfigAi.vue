<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { cloneDeep } from 'es-toolkit/object'
import { isEqual } from 'es-toolkit/predicate'
import { useI18n } from 'vue-i18n'

import { authFetch } from '@/composables/authFetch'
import { useUnsavedGuard } from '@/composables/useUnsavedGuard'
import UnsavedBar from '@/components/config/UnsavedBar.vue'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'

type Provider = Exclude<AiProvider, ''>
type AiFunction = 'script' | 'voice' | 'image' | 'video'

const FUNCTIONS: AiFunction[] = ['script', 'voice', 'image', 'video']

/** What each provider is used for here. Video clips are ordered through OpenRouter only. */
const PROVIDERS: { id: Provider; name: string; functions: AiFunction[] }[] = [
    { id: 'anthropic', name: 'Anthropic (Claude)', functions: ['script'] },
    { id: 'openai', name: 'OpenAI', functions: ['script', 'voice', 'image'] },
    { id: 'openrouter', name: 'OpenRouter', functions: ['script', 'voice', 'image', 'video'] },
]

const { t } = useI18n()
const authStore = useAuth()
const indexStore = useIndex()

const settings = ref({} as AiSettings)
const savedSettings = ref({} as AiSettings)
const keys = reactive<Record<Provider, string>>({ anthropic: '', openai: '', openrouter: '' })
const clear = reactive<Record<Provider, boolean>>({ anthropic: false, openai: false, openrouter: false })
const models = reactive<Record<AiFunction, AiModel[]>>({ script: [], voice: [], image: [], video: [] })
const loadingModels = reactive<Record<AiFunction, boolean>>({
    script: false,
    voice: false,
    image: false,
    video: false,
})
const loading = ref(true)
const saving = ref(false)

const ready = computed<Record<AiFunction, boolean>>(() => ({
    script: isReady(savedSettings.value.script_provider, savedSettings.value.script_model),
    voice: isReady(savedSettings.value.voice_provider, savedSettings.value.voice_model),
    image: isReady(savedSettings.value.image_provider, savedSettings.value.image_model),
    video: isReady(savedSettings.value.video_provider, savedSettings.value.video_model),
}))

useUnsavedGuard(isChanged, () => t('config.leaveUnsaved'))

onMounted(getSettings)

function keySet(provider: Provider): boolean {
    return savedSettings.value[`${provider}_key_set`]
}

function isReady(provider: AiProvider, model: string) {
    return provider !== '' && model !== '' && keySet(provider)
}

function reset() {
    for (const provider of PROVIDERS) {
        keys[provider.id] = ''
        clear[provider.id] = false
    }
}

async function getSettings() {
    loading.value = true

    try {
        settings.value = await authFetch<AiSettings>('/api/global/ai')
        savedSettings.value = cloneDeep(settings.value)
        reset()
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    } finally {
        loading.value = false
    }
}

function isChanged() {
    return (
        PROVIDERS.some((provider) => keys[provider.id].length > 0 || clear[provider.id]) ||
        !isEqual(settings.value, savedSettings.value)
    )
}

async function save() {
    saving.value = true

    try {
        settings.value = await authFetch<AiSettings>('/api/global/ai', {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                anthropic_key: keys.anthropic,
                openai_key: keys.openai,
                openrouter_key: keys.openrouter,
                clear_anthropic_key: clear.anthropic,
                clear_openai_key: clear.openai,
                clear_openrouter_key: clear.openrouter,
                script_provider: settings.value.script_provider,
                script_model: settings.value.script_model,
                voice_provider: settings.value.voice_provider,
                voice_model: settings.value.voice_model,
                image_provider: settings.value.image_provider,
                image_model: settings.value.image_model,
                video_provider: settings.value.video_provider,
                video_model: settings.value.video_model,
            }),
        })
        savedSettings.value = cloneDeep(settings.value)
        reset()
        indexStore.msgAlert('success', t('ai.saved'), 2)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 5)
    } finally {
        saving.value = false
    }
}

/** Asks the provider of a function for its models, with the saved key. */
async function loadModels(target: AiFunction) {
    const provider = settings.value[`${target}_provider`]

    if (!provider) return

    loadingModels[target] = true

    try {
        models[target] = await authFetch<AiModel[]>(`/api/global/ai/models?provider=${provider}&function=${target}`)

        if (models[target].length === 0) indexStore.msgAlert('warning', t('ai.noModels'), 4)
    } catch (error) {
        models[target] = []
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 6)
    } finally {
        loadingModels[target] = false
    }
}

function providerChanged(target: AiFunction) {
    models[target] = []
    settings.value[`${target}_model`] = ''
}
</script>

<template>
    <div v-if="authStore.role === 'global_admin'" class="w-full max-w-200">
        <h1 class="page-title">{{ t('ai.title') }}</h1>
        <p class="page-lead">{{ t('ai.help') }}</p>

        <form v-if="!loading" class="mt-5 flex flex-col gap-1" @submit.prevent="save">
            <h2 class="section-title">{{ t('ai.keys') }}</h2>
            <p class="text-sm text-base-content/70">{{ t('ai.keysHelp') }}</p>
            <fieldset v-for="provider in PROVIDERS" :key="provider.id" class="fieldset">
                <legend class="fieldset-legend">{{ provider.name }}</legend>
                <div class="flex flex-wrap items-center gap-2">
                    <input
                        v-model="keys[provider.id]"
                        type="password"
                        autocomplete="new-password"
                        class="input grow"
                        :aria-label="t('ai.keyOf', { provider: provider.name })"
                        :disabled="clear[provider.id]"
                        :placeholder="t(settings[`${provider.id}_key_set`] ? 'ai.keyConfigured' : 'ai.keyPlaceholder')"
                    />
                    <label v-if="settings[`${provider.id}_key_set`]" class="fieldset-label text-base-content">
                        <input v-model="clear[provider.id]" type="checkbox" class="checkbox checkbox-sm" />
                        {{ t('ai.removeKey') }}
                    </label>
                </div>
            </fieldset>

            <template v-for="target in FUNCTIONS" :key="target">
                <h2 class="section-title mt-6 flex items-center gap-2">
                    {{ t(`ai.${target}`) }}
                    <span class="badge badge-sm" :class="ready[target] ? 'badge-success' : 'badge-ghost'">
                        {{ t(ready[target] ? 'config.serviceActive' : 'config.serviceOff') }}
                    </span>
                </h2>
                <p class="text-sm text-base-content/70">{{ t(`ai.${target}Help`) }}</p>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('ai.provider') }}</legend>
                    <select
                        v-model="settings[`${target}_provider`]"
                        class="select w-full"
                        @change="providerChanged(target)"
                    >
                        <option value="">{{ t('ai.noProvider') }}</option>
                        <option
                            v-for="provider in PROVIDERS.filter((item) => item.functions.includes(target))"
                            :key="provider.id"
                            :value="provider.id"
                        >
                            {{ provider.name }}
                        </option>
                    </select>
                </fieldset>
                <fieldset v-if="settings[`${target}_provider`]" class="fieldset">
                    <legend class="fieldset-legend">{{ t('ai.model') }}</legend>
                    <div class="flex flex-wrap items-center gap-2">
                        <input
                            v-model="settings[`${target}_model`]"
                            type="text"
                            class="input grow"
                            maxlength="200"
                            :list="`ai-models-${target}`"
                            :placeholder="t('ai.modelPlaceholder')"
                        />
                        <datalist :id="`ai-models-${target}`">
                            <option v-for="model in models[target]" :key="model.id" :value="model.id">
                                {{ model.name }}
                            </option>
                        </datalist>
                        <button
                            type="button"
                            class="btn btn-sm btn-outline"
                            :disabled="loadingModels[target] || !keySet(settings[`${target}_provider`] as Provider)"
                            @click="loadModels(target)"
                        >
                            <span
                                v-if="loadingModels[target]"
                                class="loading loading-spinner loading-xs"
                                aria-hidden="true"
                            />
                            <i v-else class="bi-list-ul" aria-hidden="true" />
                            {{ t('ai.listModels') }}
                        </button>
                    </div>
                    <p class="label whitespace-normal">
                        {{
                            keySet(settings[`${target}_provider`] as Provider)
                                ? t('ai.modelHelp', { count: models[target].length })
                                : t('ai.saveKeyFirst')
                        }}
                    </p>
                </fieldset>
            </template>

            <p class="mt-6 text-xs text-base-content/70">{{ t('ai.privacy') }}</p>

            <UnsavedBar :dirty="isChanged()" :saving="saving" @save="save" @discard="getSettings" />
        </form>
    </div>
</template>
