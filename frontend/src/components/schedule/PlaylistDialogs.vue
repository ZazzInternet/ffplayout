<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import GenericModal from '@/components/utils/GenericModal.vue'

import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useLibrary } from '@/stores/library'
import { usePlaylist } from '@/stores/playlist'

const emit = defineEmits<{
    /** Show another playlist in the editor, after the open one was deleted. */
    select: [id: number]
}>()

const { t } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const library = useLibrary()
const playlistStore = usePlaylist()

const busy = ref(false)
const channel = computed(() => configStore.channels[configStore.i]?.id)

/** Becoming the default: the playlist loses its entries and loops. */
const makesDefault = computed(() => Boolean(library.pendingDefault && !library.pendingDefault.is_default))
const defaultEntries = computed(() => (library.pendingDefault ? library.entryCount(library.pendingDefault.id) : 0))
const deleteEntries = computed(() => (library.pendingDelete ? library.entryCount(library.pendingDelete.id) : 0))

function fail(error: unknown) {
    indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
}

async function confirmDefault(confirmed: boolean) {
    const playlist = library.pendingDefault

    if (!confirmed || !playlist || !channel.value || busy.value) {
        library.pendingDefault = null
        return
    }

    busy.value = true

    try {
        await library.setDefault(channel.value, playlist.is_default ? null : playlist.id)
        indexStore.msgAlert(
            'success',
            t(playlist.is_default ? 'library.defaultRemoved' : 'library.defaultSet', { name: playlist.name }),
            3,
        )
        library.pendingDefault = null
    } catch (error) {
        fail(error)
    } finally {
        busy.value = false
    }
}

async function confirmDelete(confirmed: boolean) {
    const playlist = library.pendingDelete

    if (!confirmed || !playlist || !channel.value || busy.value) {
        library.pendingDelete = null
        return
    }

    busy.value = true

    try {
        await library.remove(channel.value, playlist.id)
        indexStore.msgAlert('warning', t('library.deleted', { name: playlist.name }), 2)
        library.pendingDelete = null

        if (playlistStore.listId === playlist.id) {
            // Nothing of the deleted playlist is left to save.
            playlistStore.close()
            emit('select', library.defaultPlaylist?.id ?? library.playlists[0]?.id ?? 0)
        }
    } catch (error) {
        fail(error)
    } finally {
        busy.value = false
    }
}
</script>
<template>
    <GenericModal
        :show="Boolean(library.pendingDefault)"
        :title="t(makesDefault ? 'library.setDefault' : 'library.unsetDefault')"
        :confirm-label="t(makesDefault ? 'library.setDefaultConfirm' : 'library.unsetDefaultConfirm')"
        :confirm-disabled="busy"
        :modal-action="confirmDefault"
    >
        <div class="flex w-full flex-col gap-2 md:w-[28rem]">
            <template v-if="makesDefault">
                <p>{{ t('library.setDefaultQuestion', { name: library.pendingDefault?.name ?? '' }) }}</p>
                <ul class="list-disc ps-5 text-sm text-base-content/80">
                    <li>{{ t('library.setDefaultLoops') }}</li>
                    <li v-if="library.defaultPlaylist">
                        {{ t('library.setDefaultReplaces', { name: library.defaultPlaylist.name }) }}
                    </li>
                    <li v-if="defaultEntries > 0" class="text-warning">
                        {{ t('library.setDefaultEntries', { count: defaultEntries }, defaultEntries) }}
                    </li>
                </ul>
            </template>
            <p v-else>{{ t('library.unsetDefaultQuestion', { name: library.pendingDefault?.name ?? '' }) }}</p>
        </div>
    </GenericModal>

    <GenericModal
        :show="Boolean(library.pendingDelete)"
        :title="t('library.delete')"
        :confirm-label="t('library.deleteConfirm')"
        variant="danger"
        :confirm-disabled="busy"
        :modal-action="confirmDelete"
    >
        <div class="flex w-full flex-col gap-2 md:w-[28rem]">
            <p>{{ t('library.deleteQuestion', { name: library.pendingDelete?.name ?? '' }) }}</p>
            <p v-if="deleteEntries > 0" class="text-sm text-warning">
                <i class="bi-calendar-x" aria-hidden="true" />
                {{ t('library.deleteEntries', { count: deleteEntries }, deleteEntries) }}
            </p>
            <p v-if="library.pendingDelete?.is_default" class="text-sm text-warning">
                <i class="bi-exclamation-triangle-fill" aria-hidden="true" />
                {{ t('library.deleteDefault') }}
            </p>
        </div>
    </GenericModal>
</template>
