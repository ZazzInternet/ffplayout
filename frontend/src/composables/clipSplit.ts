/**
 * Where a clip is cut when it is split into `cuts + 1` equal parts.
 *
 * The parts cover the clip as it plays, from its in point to its out point,
 * so a clip that starts later in its file is split within that range.
 */
export function splitPoints(inPoint: number, outPoint: number, cuts: number): number[] {
    const count = Math.max(0, Math.floor(cuts))
    const span = outPoint - inPoint

    if (count === 0 || !(span > 0)) return []

    return Array.from({ length: count }, (_, index) => inPoint + (span / (count + 1)) * (index + 1))
}
