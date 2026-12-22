import { describe, expect, test } from 'vitest'
import { dragTo, dropIndex, edgeSpeed, isDraggedOut, type Span } from './sortable'

/** Список с зазором 2px, как в полосе вкладок; начало не в нуле, как на экране. */
function row(sizes: number[], origin = 78): Span[] {
  let start = origin
  return sizes.map((size) => {
    const span = { start, size }
    start += size + 2
    return span
  })
}
const equal = (n: number, size = 220) => row(Array(n).fill(size))
const FAR = 100_000

describe('dragTo', () => {
  test.each([2, 3, 5, 30])('вкладок: %i — любая доходит до обоих краёв', (n) => {
    const spans = equal(n)
    for (let i = 0; i < n; i++) {
      expect(dragTo(spans, i, FAR).target).toBe(n - 1)
      expect(dragTo(spans, i, -FAR).target).toBe(0)
    }
  })

  test('разные ширины: широкая и узкая доходят до обоих краёв', () => {
    for (const sizes of [[220, 76], [76, 220], [36, 220, 120, 76], [300, 40, 40, 40]]) {
      const spans = row(sizes)
      for (let i = 0; i < sizes.length; i++) {
        expect(dragTo(spans, i, FAR).target).toBe(sizes.length - 1)
        expect(dragTo(spans, i, -FAR).target).toBe(0)
      }
    }
  })

  test('место меняется, когда ведущий край перешёл центр соседа, в обе стороны', () => {
    const spans = equal(5, 200)
    // До центра соседа: зазор 2 и половина ширины 100.
    expect(dragTo(spans, 2, 101).target).toBe(2)
    expect(dragTo(spans, 2, 103).target).toBe(3)
    expect(dragTo(spans, 2, -101).target).toBe(2)
    expect(dragTo(spans, 2, -103).target).toBe(1)
    expect(dragTo(spans, 2, 103 + 202).target).toBe(4)
    expect(dragTo(spans, 2, -103 - 202).target).toBe(0)
  })

  test('порог зависит от ширины соседа, а не самой вкладки', () => {
    const spans = row([300, 40, 200])
    expect(dragTo(spans, 0, 21).target).toBe(0)
    expect(dragTo(spans, 0, 23).target).toBe(1)
    expect(dragTo(spans, 2, -23).target).toBe(1)
  })

  test('возврат на своё место', () => {
    const spans = equal(3)
    for (const [i, moves] of [[0, [FAR, 50, 0]], [2, [-FAR, -50, 0]], [1, [FAR, -FAR, 0]]] as const) {
      expect(dragTo(spans, i, moves[0]).target).not.toBe(i)
      expect(dragTo(spans, i, moves[2])).toEqual({ delta: 0, target: i })
    }
    expect(dragTo(spans, 0, 50).target).toBe(0)
    expect(dragTo(spans, 2, -50).target).toBe(2)
  })

  test('за пределы списка не выезжает; единственная вкладка стоит', () => {
    const spans = equal(3)
    expect(dragTo(spans, 0, FAR).delta).toBe(444)
    expect(dragTo(spans, 1, -FAR).delta).toBe(-222)
    expect(dragTo(equal(1), 0, FAR)).toEqual({ delta: 0, target: 0 })
  })
})

describe('edgeSpeed', () => {
  const view: Span = { start: 100, size: 600 }

  test('в середине стоит', () => {
    for (const p of [156, 300, 400, 644]) expect(edgeSpeed(p, view)).toBe(0)
  })

  test('к началу — минус, к концу — плюс, симметрично', () => {
    expect(edgeSpeed(110, view)).toBeLessThan(0)
    expect(edgeSpeed(690, view)).toBeGreaterThan(0)
    expect(edgeSpeed(110, view)).toBeCloseTo(-edgeSpeed(690, view))
  })

  test('чем ближе к краю, тем быстрее; за краем скорость предельная', () => {
    const speeds = [645, 660, 680, 699].map((p) => edgeSpeed(p, view))
    expect(speeds).toEqual([...speeds].sort((a, b) => a - b))
    expect(new Set(speeds).size).toBe(4)
    // У границы полосы начинается почти с нуля, без рывка.
    expect(speeds[0]).toBeLessThan(5)
    expect(edgeSpeed(700, view)).toBe(1200)
    expect(edgeSpeed(5000, view)).toBe(1200)
    expect(edgeSpeed(-5000, view)).toBe(-1200)
  })

  test('в узком окне середина остаётся спокойной', () => {
    expect(edgeSpeed(130, { start: 100, size: 60 })).toBe(0)
    expect(edgeSpeed(100, { start: 100, size: 60 })).toBe(-1200)
  })
})

describe('вытаскивание из списка', () => {
  const area = { left: 0, top: 0, right: 1000, bottom: 40 }

  test('начинается с запасом за любым краем', () => {
    expect(isDraggedOut(500, 20, area)).toBe(false)
    expect(isDraggedOut(500, 60, area)).toBe(false)
    expect(isDraggedOut(500, 70, area)).toBe(true)
    expect(isDraggedOut(500, -30, area)).toBe(true)
    expect(isDraggedOut(-30, 20, area)).toBe(true)
    expect(isDraggedOut(1030, 20, area)).toBe(true)
  })

  test('место в другой полосе — по серединам вкладок', () => {
    const tabs = [0, 100, 200].map((start) => ({ start, size: 98 }))
    expect(dropIndex(tabs, 10)).toBe(0)
    expect(dropIndex(tabs, 60)).toBe(1)
    expect(dropIndex(tabs, 210)).toBe(2)
    expect(dropIndex(tabs, 900)).toBe(3)
    expect(dropIndex([], 5)).toBe(0)
  })
})
