import { describe, expect, it } from 'vitest'
import { compare, facts } from './compare'

describe('сравнение двух вкладок', () => {
  it('сопоставляет подписанные поля независимо от регистра и порядка', () => {
    expect(compare('Модель A\nВес: 8 кг\nЦена: 90 CHF', '120 CHF\nВЕС\t10 кг\nЦвет — серый')).toEqual([
      { label: 'Вес', left: '8 кг', right: '10 кг' },
      { label: 'Цена', left: '90 CHF', right: '120 CHF' },
    ])
  })

  it('оставляет валюту и не пересчитывает цены', () => {
    expect(compare('CHF 1 250', '1 400 €')[0]).toEqual({ label: 'Цена', left: 'CHF 1 250', right: '1 400 €' })
  })

  it('без общих полей даёт фрагменты с видимыми управляющими символами', () => {
    expect(compare('Первая\nстраница', 'Вторая\u202e')[0]).toEqual({
      label: 'Фрагменты страниц', left: 'Первая страница', right: 'Вторая⟨U+202E⟩',
    })
  })

  it('ограничивает размер результата', () => {
    expect(facts('x'.repeat(100000)).excerpt).toHaveLength(360)
    const lines = Array.from({ length: 150 }, (_, i) => 'Параметр ' + i + ': значение').join('\n')
    expect(compare(lines, lines)).toHaveLength(20)
  })
})
