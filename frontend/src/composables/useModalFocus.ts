import { nextTick, onBeforeUnmount, watch, type Ref } from 'vue'

/** Open dialogs, the topmost last; only it answers to Escape. */
const openDialogs: symbol[] = []

/**
 * Makes a dialog behave like one: it takes the focus when it opens, gives it
 * back when it closes, and Escape closes it, also when the focus is outside.
 */
export function useModalFocus(isOpen: () => boolean, dialog: Ref<HTMLElement | undefined>, close: () => unknown) {
    const id = Symbol('dialog')
    let returnFocus: HTMLElement | null = null

    function onKeydown(event: KeyboardEvent) {
        if (event.key !== 'Escape' || openDialogs[openDialogs.length - 1] !== id) return

        event.preventDefault()
        event.stopPropagation()
        close()
    }

    function release() {
        const index = openDialogs.indexOf(id)

        if (index < 0) return

        openDialogs.splice(index, 1)
        window.removeEventListener('keydown', onKeydown, true)
        returnFocus?.focus?.()
        returnFocus = null
    }

    watch(
        isOpen,
        async (open) => {
            if (!open) {
                release()
                return
            }

            if (openDialogs.includes(id)) return

            returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null
            openDialogs.push(id)
            window.addEventListener('keydown', onKeydown, true)

            await nextTick()

            // Fields that focus themselves keep the focus.
            if (!dialog.value?.contains(document.activeElement)) dialog.value?.focus()
        },
        { immediate: true },
    )

    onBeforeUnmount(release)
}
