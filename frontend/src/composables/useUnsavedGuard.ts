import { onBeforeUnmount, onMounted } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'

/**
 * Asks before edits that are not saved get lost: when the page is left
 * inside the app, and when the tab is reloaded or closed.
 *
 * `message` is shown for navigation inside the app; browsers show their own
 * text when a tab is closed.
 */
export function useUnsavedGuard(isDirty: () => boolean, message: () => string) {
    function warnBeforeUnload(event: BeforeUnloadEvent) {
        if (isDirty()) event.preventDefault()
    }

    onMounted(() => window.addEventListener('beforeunload', warnBeforeUnload))
    onBeforeUnmount(() => window.removeEventListener('beforeunload', warnBeforeUnload))
    onBeforeRouteLeave(() => !isDirty() || window.confirm(message()))
}
