import { expect, test } from 'vitest'
import { findStatus } from './find'

test('состояния поиска', () => {
  const at = (current: number, total: number, final = true) => ({ current, total, final })
  expect(findStatus('', at(1, 5)).text).toBe('')
  expect(findStatus('а', null).text).toBe('Ищем…')
  expect(findStatus('а', at(0, 0, false)).text).toBe('Ищем…')
  expect(findStatus('а', at(0, 0))).toEqual({ text: 'Не найдено', spoken: 'Не найдено', missing: true })
  expect(findStatus('а', at(3, 17))).toEqual({ text: '3 из 17', spoken: 'Совпадение 3 из 17', missing: false })
  // Пока число растёт, VoiceOver молчит.
  expect(findStatus('а', at(1, 200, false))).toEqual({ text: '1 из 200+', spoken: '', missing: false })
  expect(findStatus('а', at(3, 12_480)).text.replace(/\s/g, ' ')).toBe('3 из 12 480')
})
