/**
 * Text overlay placement as the backend reads `position_x` / `position_y`:
 * `center`, `end:N` (N pixels from the right/bottom edge) or `N` (pixels from the left/top edge).
 * N is a whole number and may be negative; anything else is treated as `0`.
 */
import type { GraphicAlign } from './graphicsLayout.ts'

export interface TextPlacement {
    align: GraphicAlign
    offset: number
}

const integer = (value: string) => (/^[+-]?\d+$/.test(value) ? Number(value) : undefined)

export function parseTextPosition(value: string): TextPlacement {
    const text = String(value ?? '').trim()
    if (text.toLowerCase() === 'center') return { align: 'center', offset: 0 }
    if (text.startsWith('end:')) {
        const offset = integer(text.slice(4))
        if (offset !== undefined) return { align: 'end', offset }
    }
    return { align: 'start', offset: integer(text) ?? 0 }
}

export function formatTextPosition(placement: TextPlacement): string {
    if (placement.align === 'center') return 'center'
    const offset = Number.isFinite(placement.offset) ? Math.round(placement.offset) : 0
    return placement.align === 'end' ? `end:${offset}` : String(offset)
}

/**
 * Turn a dragged box (start edge and length along one axis, in preview pixels) into a placement:
 * snapped to the centre within six preview pixels, otherwise measured from the nearer edge.
 */
export function textPlacementFromBox(
    start: number,
    length: number,
    preview: number,
    canvas: number,
    snap = true,
): TextPlacement {
    if (![start, length, preview, canvas].every(Number.isFinite) || preview <= 0 || canvas <= 0)
        return { align: 'start', offset: 0 }
    const centre = start + length / 2
    if (snap && Math.abs(centre - preview / 2) <= 6) return { align: 'center', offset: 0 }
    const scale = canvas / preview
    return centre < preview / 2
        ? { align: 'start', offset: Math.max(0, Math.round(start * scale)) }
        : { align: 'end', offset: Math.max(0, Math.round((preview - start - length) * scale)) }
}

/** Anchor presets keep an existing edge distance when it already looks like a margin. */
export function textAnchorPlacement(
    align: GraphicAlign,
    current: TextPlacement,
    canvas: number,
    margin: number,
): TextPlacement {
    if (align === 'center') return { align, offset: 0 }
    const keep = current.align !== 'center' && current.offset >= 0 && current.offset <= canvas / 4
    return { align, offset: keep ? current.offset : margin }
}
