import { expect, test } from 'vitest'
import type { Download, DownloadState } from '../downloads/types'
import { closeQuestion } from './close'

const file = (state: DownloadState, name = 'отчёт.pdf'): Download => ({
  id: name,
  name,
  host: 'a.example',
  received: 1,
  total: 2,
  speed: null,
  state,
})

test('вопрос нужен только при незавершённой загрузке', () => {
  expect(closeQuestion([])).toBeNull()
  expect(closeQuestion([file('done'), file('failed'), file('cancelled'), file('dangerous')])).toBeNull()
  expect(closeQuestion([file('paused'), file('done')])?.text).toContain('Файл «отчёт.pdf» ещё не скачан.')
  expect(closeQuestion([file('running'), file('running'), file('paused')])?.title).toBe('Остановить 3 загрузки?')
})

test('длинное имя сокращается в середине, подмена видна', () => {
  const { text } = closeQuestion([file('running', `\u202e${'а'.repeat(100)}.dmg`)])!
  expect(text).toMatch(/«⟨U\+202E⟩а+…аааа\.dmg»/)
  expect(text).not.toContain('\u202e')
})
