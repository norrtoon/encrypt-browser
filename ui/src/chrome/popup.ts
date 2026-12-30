/**
 * Окошко поверх страницы (docs/suggestions.md). Служебная вьюшка кончается под полосой,
 * поэтому всё, что ниже, живёт во втором окне: интерфейс открывает его через `window.open`,
 * а ядро ставит поверх вкладок. Документ у него свой, но код и данные общие, поэтому
 * содержимое рисуется отсюда, без сообщений через ядро.
 *
 * Фокус получают форма закладки, меню и загрузки. Углы и тень системные.
 */
import { mount, unmount, type Component } from 'svelte'
import type { Command } from './ipc'

export interface Place {
  x: number
  y: number
  width: number
  height: number
}

export class Popup {
  #send: (command: Command) => void
  #window: Window | null = null
  #ready: Promise<void> | null = null
  #content: { of: Component<any>; instance: Record<string, unknown> } | null = null
  /** Номер последнего показа: пока грузятся стили, окошко могли закрыть. */
  #turn = 0
  #focus = false
  onhide?: () => void

  constructor(send: (command: Command) => void) {
    this.#send = send
  }

  /** Загружаем стили при наведении, до первого клика. Открытое меню не заменяем. */
  prepareEditor() {
    if (this.#focus && this.#window && !this.#window.closed) return
    this.#turn++
    // Без жеста окно может быть заблокировано. В этом случае show повторит попытку.
    void this.#open(true).catch(() => {})
  }

  /** Открывает окошко, если его ещё нет. Стоит несколько миллисекунд, поэтому не при запуске. */
  #open(focus: boolean): Promise<void> {
    // CEF задаёт возможность фокуса при создании окошка. При смене режима заменяем его.
    if (focus !== this.#focus) {
      this.#focus = focus
      this.#ready = null
      if (this.#content) void unmount(this.#content.instance)
    }
    if (this.#ready && this.#window && !this.#window.closed) return this.#ready
    this.#content = null
    this.#window = window.open('about:blank', focus ? 'encryptBookmark' : '_blank', 'popup')
    const doc = this.#window?.document
    if (!doc) return Promise.reject(new Error('popup: окно не открылось'))
    if (focus) {
      const editor = this.#window
      editor?.addEventListener('keydown', (event) => {
        if (event.key === 'Escape' && editor === this.#window) this.hide()
      })
      editor?.addEventListener('blur', () => {
        if (editor === this.#window && this.#focus && this.#content) this.hide()
      })
    }
    doc.documentElement.lang = 'ru'
    doc.body.style.cssText = 'margin:0;overflow:hidden;background:var(--surface-overlay)'
    const styles = [...document.querySelectorAll<HTMLElement>('link[rel=stylesheet],style')].map((from) => {
      const copy = doc.importNode(from, true)
      // У пустой страницы нет своего адреса: ссылка должна быть полной.
      if (copy.localName === 'link') (copy as HTMLLinkElement).href = (from as HTMLLinkElement).href
      const loaded =
        copy.localName === 'link'
          ? new Promise<void>((done) => {
              copy.onload = () => done()
              copy.onerror = () => done()
            })
          : undefined
      doc.head.append(copy)
      return loaded
    })
    this.#ready = Promise.all(styles).then(() => {})
    return this.#ready
  }

  /** Показывает `component` на месте `place` (координаты интерфейса). */
  async show<P extends Record<string, any>>(component: Component<P>, props: P, place: Place, focus = false) {
    const turn = ++this.#turn
    await this.#open(focus)
    if (turn !== this.#turn || !this.#window) return
    const root = this.#window.document.documentElement
    // Тема — в стиле и классах корня.
    for (const { name, value } of document.documentElement.attributes)
      if (root.getAttribute(name) !== value) root.setAttribute(name, value)
    if (focus || this.#content?.of !== component) {
      if (this.#content) void unmount(this.#content.instance)
      this.#content = {
        of: component,
        instance: mount(component, { target: this.#window.document.body, props }) as Record<string, unknown>,
      }
    }
    this.#send({
      type: 'ShowPopup',
      x: Math.round(place.x),
      y: Math.round(place.y),
      width: Math.round(place.width),
      height: Math.round(place.height),
    })
  }

  hide() {
    this.onhide?.()
    this.#turn++
    if (this.#focus && this.#content) {
      void unmount(this.#content.instance)
      this.#content = null
    }
    this.#send({ type: 'HidePopup' })
  }
}
