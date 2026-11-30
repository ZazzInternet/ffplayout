import { onBeforeUnmount, onMounted } from 'vue'

/**
 * Runs `task` now and then every `interval` milliseconds while the component
 * is mounted and the page is visible. A slow run delays the next one instead
 * of overlapping it.
 */
export function usePolling(task: () => Promise<unknown>, interval: number) {
    let timer: ReturnType<typeof setTimeout> | undefined
    let disposed = false
    let running = false

    async function run() {
        clearTimeout(timer)

        if (disposed || running || document.hidden) return

        running = true

        try {
            await task()
        } catch {
            // The next run retries.
        } finally {
            running = false

            if (!disposed) timer = setTimeout(run, interval)
        }
    }

    function onVisibilityChange() {
        if (!document.hidden) void run()
    }

    onMounted(() => {
        document.addEventListener('visibilitychange', onVisibilityChange)
        void run()
    })

    onBeforeUnmount(() => {
        disposed = true
        clearTimeout(timer)
        document.removeEventListener('visibilitychange', onVisibilityChange)
    })

    return { refresh: run }
}
