import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { useUnsavedGuard } from '@/composables/useUnsavedGuard'
import { useConfig, type PlayoutSection } from '@/stores/config'
import { useIndex } from '@/stores/index'

/**
 * A settings page that edits some sections of the playout settings.
 *
 * It saves only its own sections, says when they differ from what is stored
 * and asks before leaving with unsaved changes. `afterSave` receives the
 * answer of the server, for example to offer a restart.
 */
export function usePlayoutForm(
    sections: PlayoutSection[],
    afterSave?: (update: Awaited<ReturnType<ReturnType<typeof useConfig>['savePlayoutSections']>>) => unknown,
) {
    const { t } = useI18n()
    const configStore = useConfig()
    const indexStore = useIndex()
    const saving = ref(false)
    /** Why the last save failed; kept in view until the next try. */
    const error = ref('')

    const dirty = computed(() => Boolean(configStore.playoutSaved?.general) && configStore.sectionsDirty(sections))

    async function save() {
        if (saving.value) return

        saving.value = true
        error.value = ''

        try {
            const update = await configStore.savePlayoutSections(sections)

            indexStore.msgAlert('success', t('config.updatePlayoutSuccess'), 2)
            await afterSave?.(update)
        } catch (failure) {
            error.value = failure instanceof Error ? failure.message : String(failure)
            indexStore.msgAlert('error', error.value, 4)
        } finally {
            saving.value = false
        }
    }

    function discard() {
        configStore.discardSections(sections)
        error.value = ''
    }

    useUnsavedGuard(
        () => dirty.value,
        () => t('config.leaveUnsaved'),
    )

    return { dirty, saving, error, save, discard }
}
