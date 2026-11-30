import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { locales } from '@/i18n'
import { useIndex } from '@/stores/index'

export type ThemeChoice = 'system' | 'light' | 'dark'

function storedTheme(): ThemeChoice {
    try {
        const saved = localStorage.getItem('theme')

        return saved === 'dark' || saved === 'light' ? saved : 'system'
    } catch {
        return 'system'
    }
}

// Shared by every component, so the header and the settings page stay in sync.
const theme = ref<ThemeChoice>(storedTheme())

/** Theme and language of this browser. */
export function usePreferences() {
    const { locale } = useI18n()
    const indexStore = useIndex()

    function setTheme(choice: ThemeChoice) {
        theme.value = choice

        try {
            if (choice === 'system') {
                localStorage.removeItem('theme')
            } else {
                localStorage.setItem('theme', choice)
            }
        } catch {
            // The theme still applies to this page when storage is blocked.
        }

        indexStore.darkMode =
            choice === 'dark' || (choice === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches)
    }

    function toggleTheme() {
        setTheme(indexStore.darkMode ? 'light' : 'dark')
    }

    function setLanguage(code: string) {
        locale.value = code

        try {
            localStorage.setItem('language', code)
        } catch {
            // The language still applies to this page when storage is blocked.
        }
    }

    const language = computed(() => locales.find((item) => item.code === locale.value) ?? locales[1]!)

    return { theme, setTheme, toggleTheme, language, setLanguage, locales }
}
