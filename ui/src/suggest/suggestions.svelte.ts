/**
 * Подсказки адресной строки: что показать, что выбрано и когда закрыть. Подбирает их ядро
 * (docs/suggestions.md), список рисуется в окошке поверх страницы.
 */
import type { Component } from 'svelte'
import type { Command, IpcEvent } from '../chrome/ipc'
import type { Place } from '../chrome/popup'
import { announce, listHeight, type Suggestion } from './suggest'

interface ListPopup {
  show(component: Component<{ list: Suggestions }>, props: { list: Suggestions }, place: Place): Promise<void>
  hide(): void
}

/** Просвет между адресной строкой и списком. */
const GAP = 7

export class Suggestions {
  items = $state.raw<Suggestion[]>([])
  /** Строка, выбранная стрелками; -1 — ни одной, Enter открывает набранное. */
  selected = $state(-1)
  /** Текст, к которому подобран список. */
  query = $state('')
  open = $state(false)
  /** Что прочитать вслух. */
  readonly spoken = $derived(
    this.open && this.selected >= 0 ? announce(this.items[this.selected], this.selected, this.items.length) : '',
  )

  #send: (command: Command) => void
  #popup: ListPopup
  #view: Component<{ list: Suggestions }>
  #anchor: (() => DOMRect) | null = null
  #request = 0
  #batch = 0
  #text = ''

  constructor(send: (command: Command) => void, popup: ListPopup, view: Component<{ list: Suggestions }>) {
    this.#send = send
    this.#popup = popup
    this.#view = view
  }

  /** Фокус пришёл в адресную строку. `anchor` — её место. */
  start(anchor: () => DOMRect) {
    this.#anchor = anchor
    this.#send({ type: 'EditAddress', editing: true })
  }

  /** Фокус ушёл. */
  stop() {
    this.close()
    this.#anchor = null
    this.#send({ type: 'EditAddress', editing: false })
  }

  /** Пользователь изменил текст. Прежний список остаётся до нового, но выбор снимается. */
  input(text: string) {
    this.selected = -1
    this.#text = text.trim()
    if (!this.#text) {
      this.close()
      this.#send({ type: 'Suggest', request: this.#request, text: '' })
      return
    }
    this.#send({ type: 'Suggest', request: ++this.#request, text: this.#text })
  }

  /** По кругу через «ничего не выбрано». */
  move(delta: 1 | -1) {
    const size = this.items.length + 1
    this.selected = ((this.selected + 1 + delta + size) % size) - 1
  }

  /** Открывает выбранную строку. `false` — ничего не выбрано. */
  pick(newTab: boolean, index = this.selected): boolean {
    if (!this.open || index < 0 || index >= this.items.length) return false
    this.#send({ type: 'OpenSuggestion', batch: this.#batch, index, newTab })
    this.close()
    return true
  }

  /** Закрывает список до следующего изменения текста. */
  close() {
    // Ответ на уже отправленный запрос список не откроет.
    this.#request++
    this.selected = -1
    if (!this.open) return
    this.open = false
    this.#popup.hide()
  }

  receive(event: IpcEvent) {
    if (event.type === 'PopupHidden') {
      this.close()
    } else if (event.type === 'Suggestions' && event.request === this.#request && this.#anchor) {
      if (!event.items.length) {
        // Не `close`: удалённое из истории может смениться другими совпадениями.
        this.selected = -1
        if (this.open) this.#popup.hide()
        this.open = false
        this.items = []
        return
      }
      this.#batch = event.batch
      const selected = this.items[this.selected]?.id
      this.items = event.items.map((item) => ({ ...item, id: item.kind === 'search' ? `search:${item.title}` : item.url }))
      this.selected = this.items.findIndex((item) => item.id === selected)
      this.query = this.#text
      this.open = true
      const { left, bottom, width } = this.#anchor()
      const place = { x: left, y: bottom + GAP, width, height: listHeight(this.items.length) }
      void this.#popup.show(this.#view, { list: this }, place)
    }
  }
}
