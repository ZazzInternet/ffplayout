<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import { usePreferences, type ThemeChoice } from '@/composables/usePreferences'

const { t } = useI18n()
const { theme, setTheme, language, setLanguage, locales } = usePreferences()

const themes: { value: ThemeChoice; icon: string }[] = [
    { value: 'system', icon: 'bi-circle-half' },
    { value: 'light', icon: 'bi-brightness-high' },
    { value: 'dark', icon: 'bi-moon' },
]
</script>
<template>
    <div class="w-full max-w-160">
        <h1 class="page-title">{{ t('settings.appearance') }}</h1>
        <p class="page-lead">{{ t('settings.appearanceHelp') }}</p>

        <fieldset class="mt-6">
            <legend class="section-title">{{ t('settings.theme') }}</legend>
            <div class="grid grid-cols-1 xs:grid-cols-3 gap-2 mt-2">
                <label v-for="item in themes" :key="item.value" class="choice">
                    <input
                        type="radio"
                        name="theme"
                        class="sr-only"
                        :value="item.value"
                        :checked="theme === item.value"
                        @change="setTheme(item.value)"
                    />
                    <i :class="item.icon" class="text-lg" aria-hidden="true" />
                    {{ t(`settings.themes.${item.value}`) }}
                </label>
            </div>
        </fieldset>

        <fieldset class="mt-8">
            <legend class="section-title">{{ t('settings.language') }}</legend>
            <div class="grid grid-cols-1 xs:grid-cols-2 gap-2 mt-2">
                <label v-for="item in locales" :key="item.code" class="choice" :lang="item.language">
                    <input
                        type="radio"
                        name="language"
                        class="sr-only"
                        :value="item.code"
                        :checked="language.code === item.code"
                        @change="setLanguage(item.code)"
                    />
                    {{ item.name }}
                </label>
            </div>
        </fieldset>
    </div>
</template>
<style scoped>
.choice {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    min-height: 48px;
    padding: 0 1rem;
    border: 1px solid color-mix(in oklab, var(--color-base-content) 18%, transparent);
    border-radius: 0.6rem;
    background: var(--color-base-100);
    cursor: pointer;
    transition:
        border-color 150ms ease,
        background-color 150ms ease;
}

.choice:hover {
    border-color: color-mix(in oklab, var(--color-base-content) 40%, transparent);
}

.choice:has(input:checked) {
    border-color: var(--color-accent);
    background: color-mix(in oklab, var(--color-accent) 12%, var(--color-base-100));
    font-weight: 600;
}

.choice:has(input:focus-visible) {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
}
</style>
