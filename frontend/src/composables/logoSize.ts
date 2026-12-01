export type LogoSizeMode = 'original' | 'pixels' | 'percent' | 'custom'
export type LogoSize = { mode: LogoSizeMode; width: number | ''; height: number | '' }

/** Preserve mixed units and legacy expressions in the advanced editor. */
export function parseLogoSize(value: string): LogoSize {
    if (!value.trim()) return { mode: 'original', width: '', height: '' }
    const parts = value.trim().split(/[:x]/)
    if (parts.length !== 2) return { mode: 'custom', width: '', height: '' }
    const dimensions = parts.map((part) => part.trim())
    const fixed = dimensions.filter((part) => part !== '-1')
    const mode = fixed.some((part) => part.endsWith('%')) ? 'percent' : 'pixels'
    const pattern = mode === 'percent' ? /^\d+(?:\.\d+)?%$/ : /^\d+$/
    if (fixed.some((part) => !pattern.test(part) || !Number.isFinite(Number(part.replace('%', ''))))) {
        return { mode: 'custom', width: '', height: '' }
    }
    const [width, height] = dimensions.map((part) => (part === '-1' ? '' : Number(part.replace('%', ''))))
    return { mode, width, height }
}

export function formatLogoSize(size: LogoSize): string {
    if (size.mode === 'original') return ''
    const unit = size.mode === 'percent' ? '%' : ''
    return [size.width, size.height].map((value) => (value === '' ? '-1' : `${value}${unit}`)).join(':')
}

type Pair = readonly [number, number]
const even = (value: number) => Math.max(2, Math.floor(value / 2) * 2)

/** One `logo_scale` dimension as the engine reads it; `null` means automatic (`-1`). */
function logoDimension(value: string, input: number, output: number): number | null | undefined {
    const part = value.trim()
    if (part === '-1') return null
    if (part === 'iw' || part === 'ih') return input
    if (['W', 'H', 'main_w', 'main_h'].includes(part)) return output
    if (part.endsWith('%')) {
        const text = part.slice(0, -1).trim()
        const percent = /^\+?(?:\d+\.?\d*|\.\d+)$/.test(text) ? Number(text) : NaN
        return Number.isFinite(percent) && percent > 0 ? Math.round((output * percent) / 100) : undefined
    }
    return /^\+?\d+$/.test(part) ? Number(part) : undefined
}

/**
 * Rendered logo size for a `logo_scale` value, mirroring the engine: blank keeps the source size,
 * otherwise `WIDTH:HEIGHT` (or `WIDTHxHEIGHT`) where each side is pixels, `N%` of the program
 * width/height, `iw`/`ih`, `W`/`H`/`main_w`/`main_h`, or `-1` for automatic. Results are even.
 */
export function logoDimensions(scale: string, source: Pair, canvas: Pair): [number, number] | undefined {
    if (![...source, ...canvas].every((value) => Number.isFinite(value) && value > 0)) return undefined
    if (!scale.trim()) return [even(source[0]), even(source[1])]
    const colon = scale.indexOf(':')
    const split = colon >= 0 ? colon : scale.indexOf('x')
    if (split < 0) return undefined
    const width = logoDimension(scale.slice(0, split), source[0], canvas[0])
    const height = logoDimension(scale.slice(split + 1), source[1], canvas[1])
    if (width === undefined || height === undefined) return undefined
    if (width !== null && height !== null) return [even(width), even(height)]
    if (width !== null) return [even(width), even(Math.floor((width * source[1]) / source[0]))]
    if (height !== null) return [even(Math.floor((height * source[0]) / source[1])), even(height)]
    return [even(source[0]), even(source[1])]
}

/** Sum of signed integers, the program side (`W`/`H`/`main_w`/`main_h`) and the logo side (`w`/`h`/`overlay_w`/`overlay_h`). */
function logoPositionAxis(expression: string, main: number, overlay: number): number | undefined {
    const normalized = expression
        .replaceAll('main_w', 'M')
        .replaceAll('main_h', 'M')
        .replaceAll('overlay_w', 'O')
        .replaceAll('overlay_h', 'O')
        .replace(/[WH]/g, 'M')
        .replace(/[wh]/g, 'O')
        .replaceAll('-', '+-')
    let total = 0
    for (const raw of normalized.split('+')) {
        let part = raw.trim()
        if (!part) continue
        const sign = part.startsWith('-') ? -1 : 1
        if (sign < 0) part = part.slice(1)
        if (part === 'M') total += sign * main
        else if (part === 'O') total += sign * overlay
        else if (/^\d+$/.test(part)) total += sign * Number(part)
        else return undefined
    }
    return total
}

/**
 * Pixel position for a `logo_position` value (`X:Y`). The engine only adds and subtracts whole
 * numbers and the variables above (no multiplication or division) and clamps the logo to the frame.
 */
export function logoPosition(value: string, canvas: Pair, logo: Pair): [number, number] | undefined {
    const split = value.indexOf(':')
    if (split < 0) return undefined
    const axes = [value.slice(0, split), value.slice(split + 1)].map((part, axis) =>
        logoPositionAxis(part, canvas[axis], logo[axis]),
    )
    if (axes.some((axis) => axis === undefined)) return undefined
    return axes.map((axis, index) => Math.max(0, Math.min(Math.max(0, canvas[index] - logo[index]), axis!))) as [
        number,
        number,
    ]
}

/**
 * Write a pixel position back as `X:Y`. Logos in the right/bottom half are stored relative to
 * that edge (`W-w-20`, `H-h-20`) so they stay attached to it when the logo or program size changes.
 */
export function formatLogoPosition(position: Pair, canvas: Pair, logo: Pair): string {
    return [0, 1]
        .map((axis) => {
            const free = Math.max(0, canvas[axis] - logo[axis])
            const value = Math.max(0, Math.min(free, Math.round(Number.isFinite(position[axis]) ? position[axis] : 0)))
            if (value * 2 <= free) return String(value)
            const [main, overlay] = axis === 0 ? ['W', 'w'] : ['H', 'h']
            const inset = free - value
            return inset ? `${main}-${overlay}-${inset}` : `${main}-${overlay}`
        })
        .join(':')
}

/** Store a visual size as a share of the program width, or as pixels when the logo already uses pixels. */
export function formatLogoWidth(width: number, canvas: Pair, mode: LogoSizeMode): string {
    if (mode === 'pixels') return `${Math.max(2, Math.round(width))}:-1`
    return `${Math.max(0.01, Math.round((width / canvas[0]) * 10000) / 100)}%:-1`
}
