import { shallowRef, watch } from 'vue'
import { authFetch } from '@/composables/authFetch'

export interface GraphicMetadata {
    width: number | null
    height: number | null
    source_duration: number | null
}

/** Inspect only the selected source; discard outdated results after edits/channel changes. */
/**
 * Reads the size and length of a graphic source. `missing` says that the
 * server could not read it, for example because the file does not exist.
 */
export function useGraphicSource(channel: () => number | undefined, source: () => string | undefined) {
    const info = shallowRef<GraphicMetadata>()
    const missing = shallowRef(false)
    watch(
        [channel, source],
        ([id, path], _, onCleanup) => {
            info.value = undefined
            missing.value = false
            if (!id || !path?.trim()) return
            const controller = new AbortController()
            const timer = setTimeout(async () => {
                try {
                    const result = await authFetch<GraphicMetadata>(`/api/file/${id}/media-info`, {
                        method: 'POST',
                        headers: { 'Content-Type': 'application/json' },
                        body: JSON.stringify({ source: path.trim() }),
                        signal: controller.signal,
                    })
                    if (!controller.signal.aborted) info.value = result
                } catch {
                    // Optional metadata must not prevent editing an unavailable source.
                    if (!controller.signal.aborted) missing.value = true
                }
            }, 250)
            onCleanup(() => {
                clearTimeout(timer)
                controller.abort()
            })
        },
        { immediate: true },
    )
    return { info, missing }
}

export function useGraphicMetadata(channel: () => number | undefined, source: () => string | undefined) {
    return useGraphicSource(channel, source).info
}
