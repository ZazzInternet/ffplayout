import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
    graphicAligns,
    graphicAnchorOf,
    graphicAnchorPosition,
    graphicContainPosition,
    graphicSafeMargin,
    graphicScaleLayout,
    graphicScalePercent,
    graphicScaleSize,
    graphicDragPosition,
    graphicFitSize,
    graphicResizeSize,
    graphicResizeFromCorner,
    graphicSnapPosition,
    graphicSelectionRect,
} from '../graphicsLayout.ts'
import {
    formatLogoPosition,
    formatLogoSize,
    formatLogoWidth,
    logoDimensions,
    logoPosition,
    parseLogoSize,
} from '../logoSize.ts'

test('graphic dragging uses program pixels instead of browser size and preserves clipping', () => {
    assert.deepEqual(graphicDragPosition([100, 50], [10, 10], [1920, 1080], [480, 270]), [140, 90])
    assert.deepEqual(graphicDragPosition([0, 0], [-5, -5], [1920, 1080], [480, 270]), [-20, -20])
    assert.deepEqual(graphicDragPosition([0, 0], [10.3, 0.4], [1920, 1080], [480, 270]), [42, 2])
})

test('collapsed previews and extreme drags cannot create invalid coordinates', () => {
    assert.deepEqual(graphicDragPosition([10, 20], [30, 40], [1920, 1080], [0, 0]), [10, 20])
    assert.deepEqual(graphicDragPosition([0, 0], [Infinity, NaN], [1920, 1080], [480, 270]), [0, 0])
    assert.deepEqual(graphicDragPosition([0, 0], [1e20, -1e20], [1920, 1080], [480, 270]), [2147483646, -2147483648])
})

test('logo sizing recognizes existing pixel, automatic and program-relative dimensions', () => {
    assert.deepEqual(parseLogoSize(''), { mode: 'original', width: '', height: '' })
    assert.deepEqual(parseLogoSize(' 320x180 '), { mode: 'pixels', width: 320, height: 180 })
    assert.deepEqual(parseLogoSize('100:-1'), { mode: 'pixels', width: 100, height: '' })
    assert.deepEqual(parseLogoSize('-1:12.5%'), { mode: 'percent', width: '', height: 12.5 })
})

test('logo sizing preserves legacy expressions and mixed units in the advanced editor', () => {
    for (const expression of ['iw:ih', 'W:-1', '100:12%', '12%:100', '100', 'Infinity%:-1']) {
        assert.equal(parseLogoSize(expression).mode, 'custom', expression)
    }
})

test('logo sizing round-trips both axes and automatic aspect ratio in existing storage format', () => {
    for (const value of ['100:-1', '-1:80', '320:180', '12.5%:-1', '-1:10%', '20%:10%']) {
        assert.equal(formatLogoSize(parseLogoSize(value)), value)
    }
    assert.equal(formatLogoSize({ mode: 'original', width: '', height: '' }), '')
    assert.equal(formatLogoSize({ mode: 'pixels', width: '', height: '' }), '-1:-1')
})

test('corner resizing uses program pixels and source aspect ratio at different preview scales', () => {
    assert.deepEqual(graphicResizeSize([1280, 720], [80, 45], [1920, 1080], [480, 270], [3840, 2160]), [1600, 900])
    assert.deepEqual(graphicResizeSize([1280, 720], [80, 90], [1920, 1080], [480, 540], [3840, 2160]), [1600, 900])
    assert.deepEqual(graphicResizeSize([360, 640], [45, 80], [1920, 1080], [960, 540], [1080, 1920]), [450, 800])
    const [width, height] = graphicResizeSize([1000, 1000], [0, 0], [1280, 720], [640, 360], [16, 9])
    assert.ok(Math.abs(width * 9 - height * 16) <= 25, 'a stretched override must return to the source aspect ratio')
})

test('proportional resizing stays even and within the compositor bounds', () => {
    assert.deepEqual(graphicResizeSize([1280, 720], [1e9, 1e9], [1920, 1080], [480, 270], [16, 9]), [8192, 4608])
    assert.deepEqual(graphicResizeSize([1280, 720], [-1e9, -1e9], [1920, 1080], [480, 270], [16, 9]), [4, 2])
    assert.deepEqual(graphicResizeSize([1280, 720], [10, 10], [1920, 1080], [0, 0], [16, 9]), [1280, 720])
    assert.deepEqual(graphicResizeSize([1280, 720], [Infinity, NaN], [1920, 1080], [480, 270], [16, 9]), [1280, 720])
})

test('fitting oversized and portrait sources preserves aspect and makes corner handles reachable', () => {
    assert.deepEqual(graphicFitSize([3840, 2160], [1280, 720]), [1280, 720])
    assert.deepEqual(graphicFitSize([1080, 1920], [1280, 720]), [404, 720])
    assert.deepEqual(graphicFitSize([3840, 2160], [16384, 9216]), [8192, 4608])
    assert.deepEqual(graphicFitSize([0, 0], [1280, 720]), [2, 2])
})

test('center snapping uses preview distance and shows independent alignment guides', () => {
    assert.deepEqual(graphicSnapPosition([790, 438], [320, 180], [1920, 1080], [480, 270]), {
        position: [800, 450],
        guides: [true, true],
    })
    assert.deepEqual(graphicSnapPosition([774, 450], [320, 180], [1920, 1080], [480, 270]), {
        position: [774, 450],
        guides: [false, true],
    })
    assert.deepEqual(graphicSnapPosition([790, 430], [320, 180], [1920, 1080], [1920, 1080]), {
        position: [790, 430],
        guides: [false, false],
    })
    assert.deepEqual(graphicSnapPosition([-100, 0], [2120, 1080], [1920, 1080], [480, 270]), {
        position: [-100, 0],
        guides: [true, true],
    })
    assert.deepEqual(graphicSnapPosition([10, 20], [0, NaN], [1920, 1080], [0, 270]), {
        position: [10, 20],
        guides: [false, false],
    })
})

test('top-left resizing anchors the bottom-right corner through growth, shrinkage and size limits', () => {
    for (const delta of [
        [-80, -45],
        [80, 45],
        [-1e9, -1e9],
        [1e9, 1e9],
    ] as const) {
        const result = graphicResizeFromCorner([100, 60], [1280, 720], delta, [1920, 1080], [480, 270], [16, 9], true)
        assert.equal(result.position[0] + result.size[0], 1380)
        assert.equal(result.position[1] + result.size[1], 780)
        assert.ok(result.size.every((value) => value >= 2 && value <= 8192 && value % 2 === 0))
    }
    assert.deepEqual(
        graphicResizeFromCorner([100, 60], [1280, 720], [-80, -45], [1920, 1080], [480, 270], [16, 9], true),
        {
            position: [-220, -120],
            size: [1600, 900],
        },
    )
    assert.deepEqual(graphicResizeFromCorner([100, 60], [1280, 720], [80, 45], [1920, 1080], [480, 270], [16, 9]), {
        position: [100, 60],
        size: [1600, 900],
    })
})

test('tiny selections expand only the interaction frame and keep a reachable drag area at canvas edges', () => {
    assert.deepEqual(graphicSelectionRect([100, 60], [16, 8], [1920, 1080], [480, 270]), {
        compact: true,
        left: 3,
        top: 0,
        width: 48,
        height: 48,
    })
    assert.deepEqual(graphicSelectionRect([1918, 1078], [2, 2], [1920, 1080], [480, 270]), {
        compact: true,
        left: 432,
        top: 222,
        width: 48,
        height: 48,
    })
    assert.deepEqual(graphicSelectionRect([0, 0], [2, 2], [1920, 1080], [20, 10]), {
        compact: true,
        left: 0,
        top: 0,
        width: 20,
        height: 10,
    })
    assert.equal(graphicSelectionRect([0, 0], [16, 8], [1920, 1080], [0, 0]), undefined)
})

test('selection handles depend on displayed size and retain exact geometry for larger graphics', () => {
    assert.deepEqual(graphicSelectionRect([100, 60], [192, 192], [1920, 1080], [480, 270]), {
        compact: false,
        left: 25,
        top: 15,
        width: 48,
        height: 48,
    })
    assert.equal(graphicSelectionRect([0, 0], [192, 192], [1920, 1080], [240, 135])?.compact, true)
    assert.equal(graphicSelectionRect([0, 0], [1000, 16], [1920, 1080], [480, 270])?.compact, true)
})

test('anchor presets keep an even safe margin and report the active anchor', () => {
    assert.equal(graphicSafeMargin([1920, 1080]), 54)
    assert.equal(graphicSafeMargin([1280, 720]), 36)
    const size: [number, number] = [320, 180]
    const canvas: [number, number] = [1920, 1080]
    assert.deepEqual(graphicAnchorPosition(['start', 'start'], size, canvas), [54, 54])
    assert.deepEqual(graphicAnchorPosition(['end', 'end'], size, canvas), [1546, 846])
    assert.deepEqual(graphicAnchorPosition(['center', 'center'], size, canvas), [800, 450])
    assert.deepEqual(graphicAnchorPosition(['center', 'end'], [321, 181], canvas), [800, 846])
    for (const horizontal of graphicAligns)
        for (const vertical of graphicAligns) {
            const position = graphicAnchorPosition([horizontal, vertical], size, canvas)
            assert.ok(position.every((value) => value % 2 === 0))
            assert.deepEqual(graphicAnchorOf(position, size, canvas), [horizontal, vertical])
        }
    assert.deepEqual(graphicAnchorOf([100, 846], size, canvas), [undefined, 'end'])
})

test('anchors never push full-frame or oversized graphics off their centre', () => {
    assert.deepEqual(graphicAnchorPosition(['start', 'end'], [1920, 1080], [1920, 1080]), [0, 0])
    assert.deepEqual(graphicAnchorPosition(['end', 'start'], [2000, 1080], [1920, 1080]), [-40, 0])
    // The margin shrinks with the free space and never exceeds half of it.
    assert.deepEqual(graphicAnchorPosition(['start', 'end'], [1900, 1060], [1920, 1080]), [10, 10])
    assert.deepEqual(graphicAnchorPosition(['start', 'end'], [1840, 1000], [1920, 1080]), [40, 40])
    assert.deepEqual(graphicAnchorPosition(['start', 'end'], [1800, 900], [1920, 1080]), [54, 126])
    assert.deepEqual(graphicAnchorPosition(['start', 'start'], [0, NaN], [1920, 1080]), [0, 0])
})

test('the size slider scales by program width and keeps the anchor or the centre', () => {
    assert.equal(graphicScalePercent([480, 270], [1920, 1080]), 25)
    assert.deepEqual(graphicScaleSize([400, 200], [1920, 1080], 25), [480, 240])
    assert.deepEqual(graphicScaleSize([400, 200], [1920, 1080], 1000), [8192, 4096])
    assert.deepEqual(graphicScaleSize([400, 200], [1920, 1080], 0), [2, 2])
    // Anchored bottom right: stays attached to the margin after scaling.
    const anchored = graphicScaleLayout([1546, 846], [320, 180], [320, 180], [1920, 1080], 25)
    assert.deepEqual(anchored, { size: [480, 270], position: [1386, 756] })
    // Free placement: the centre of the graphic stays where it is.
    const free = graphicScaleLayout([200, 300], [320, 180], [320, 180], [1920, 1080], 25)
    assert.deepEqual(free, { size: [480, 270], position: [120, 256] })
})

test('contained graphics cannot leave the canvas', () => {
    assert.deepEqual(graphicContainPosition([-20, 2000], [320, 180], [1920, 1080]), [0, 900])
    assert.deepEqual(graphicContainPosition([10, NaN], [2000, 180], [1920, 1080]), [0, 0])
})

test('logo size and position follow the engine expressions', () => {
    const canvas: [number, number] = [1920, 1080]
    assert.deepEqual(logoDimensions('', [401, 201], canvas), [400, 200])
    assert.deepEqual(logoDimensions('12%:-1', [400, 200], canvas), [230, 114])
    assert.deepEqual(logoDimensions('-1:10%', [400, 200], canvas), [216, 108])
    assert.deepEqual(logoDimensions('120:-1', [400, 200], canvas), [120, 60])
    assert.deepEqual(logoDimensions('320x180', [400, 200], canvas), [320, 180])
    assert.deepEqual(logoDimensions('W:ih', [400, 200], canvas), [1920, 200])
    assert.deepEqual(logoDimensions('-1:-1', [400, 200], canvas), [400, 200])
    for (const invalid of ['0%:-1', 'nan%:-1', 'iw/2:-1', '120', 'a:b'])
        assert.equal(logoDimensions(invalid, [400, 200], canvas), undefined)

    assert.deepEqual(logoPosition('W-w-20:20', canvas, [120, 60]), [1780, 20])
    assert.deepEqual(logoPosition('main_w-overlay_w-20:main_h-overlay_h-20', canvas, [120, 60]), [1780, 1000])
    assert.deepEqual(logoPosition(' 10 + 5 : H-h ', canvas, [120, 60]), [15, 1020])
    assert.deepEqual(logoPosition('-50:5000', canvas, [120, 60]), [0, 1020])
    // Like the engine, a space between a minus sign and its operand is rejected.
    for (const invalid of ['', '20', '(W-w)/2:20', 'W*2:0', 'center:0', '1.5:0', '0:H - h'])
        assert.equal(logoPosition(invalid, canvas, [120, 60]), undefined)
})

test('visual logo edits write expressions the engine reads back identically', () => {
    const canvas: [number, number] = [1920, 1080]
    const logo: [number, number] = [120, 60]
    assert.equal(formatLogoPosition([20, 20], canvas, logo), '20:20')
    assert.equal(formatLogoPosition([1780, 1000], canvas, logo), 'W-w-20:H-h-20')
    assert.equal(formatLogoPosition([1800, 1020], canvas, logo), 'W-w:H-h')
    assert.equal(formatLogoPosition([900, 510], canvas, logo), '900:510')
    assert.equal(formatLogoPosition([-10, 9999], canvas, logo), '0:H-h')
    for (const position of [
        [20, 20],
        [1780, 1000],
        [900, 510],
        [1234, 77],
    ] as [number, number][])
        assert.deepEqual(logoPosition(formatLogoPosition(position, canvas, logo), canvas, logo), position)
    assert.equal(formatLogoWidth(230, canvas, 'original'), '11.98%:-1')
    assert.equal(formatLogoWidth(230, canvas, 'pixels'), '230:-1')
    assert.deepEqual(logoDimensions(formatLogoWidth(230, canvas, 'percent'), [400, 200], canvas), [230, 114])
})
