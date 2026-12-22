/**
 * Разбор Markdown из ответа модели в дерево. Ответ — недоверенные данные:
 *
 *  - результат — дерево, а не HTML: Svelte выводит его текстовыми узлами, {@html} не нужен;
 *  - теги в ответе остаются обычным текстом (кроме <br>, который становится переносом строки);
 *  - ссылки только http(s), без логина и пароля в адресе (safeUrl);
 *  - картинки не загружаются: адрес картинки мог бы унести данные страницы без ведома пользователя;
 *  - вложенность ограничена, поиск пар линейный: ответ не может подвесить панель.
 *
 * Поддержано то, чем отвечают модели: заголовки, списки, цитаты, код, таблицы, ссылки, выделение.
 */

export type Inline =
  | { type: 'text'; text: string }
  | { type: 'code'; text: string }
  | { type: 'strong' | 'em' | 'del'; children: Inline[] }
  /** `host` заполнен, если текст ссылки выдаёт себя за другой адрес. */
  | { type: 'link'; url: string; host: string | null; children: Inline[] }
  | { type: 'br' }

export type Align = 'left' | 'center' | 'right' | null

export type Block =
  | { type: 'heading'; level: number; children: Inline[] }
  | { type: 'paragraph'; children: Inline[] }
  | { type: 'code'; lang: string; text: string }
  | { type: 'list'; ordered: boolean; start: number; items: Block[][] }
  | { type: 'quote'; children: Block[] }
  | { type: 'table'; align: Align[]; head: Inline[][]; rows: Inline[][][] }
  | { type: 'hr' }

const MAX_DEPTH = 8
const MAX_URL = 2048

/** Адрес, который можно открыть по клику, или null. */
export function safeUrl(raw: string): string | null {
  if (raw.length > MAX_URL) return null
  let url: URL
  try {
    url = new URL(raw.trim())
  } catch {
    return null
  }
  if (url.protocol !== 'https:' && url.protocol !== 'http:') return null
  if (url.username || url.password) return null
  return url.href
}

/* ---- Строчная разметка ---- */

function pushText(out: Inline[], text: string) {
  if (!text) return
  const last = out[out.length - 1]
  if (last?.type === 'text') last.text += text
  else out.push({ type: 'text', text })
}

const isSpace = (c: string | undefined) => c === undefined || /\s/.test(c)
const isWord = (c: string | undefined) => c !== undefined && /[\p{L}\p{N}_]/u.test(c)
const PUNCT = /[!-/:-@[-`{-~]/

function runLength(s: string, i: number): number {
  let n = 1
  while (s[i + n] === s[i]) n++
  return n
}

/** Границы строчного кода: начало → конец (не включая). Внутри него разметка не действует. */
function codeSpans(s: string): Map<number, number> {
  const spans = new Map<number, number>()
  const missing = new Set<number>()
  for (let i = s.indexOf('`'); i !== -1; ) {
    const n = runLength(s, i)
    let next = i + n
    if (!missing.has(n) && s[i - 1] !== '\\') {
      let j = s.indexOf('`', next)
      while (j !== -1) {
        const m = runLength(s, j)
        if (m === n) break
        j = s.indexOf('`', j + m)
      }
      if (j === -1) missing.add(n)
      else {
        spans.set(i, j + n)
        next = j + n
      }
    }
    i = s.indexOf('`', next)
  }
  return spans
}

const PLAIN = /[^\\`*_~[\]!<h\n]+/y
const BARE_URL = /https?:\/\/[^\s<>"'`]+/iy
const BR = /<br\s?\/?>/iy
const ANGLE_URL = /<(https?:\/\/[^\s<>]{1,2048})>/iy

function matchAt(re: RegExp, s: string, i: number): RegExpExecArray | null {
  re.lastIndex = i
  return re.exec(s)
}

/** Адрес, на который похож текст ссылки: «bank.example» или «https://bank.example/…». */
function claimedHost(text: string): string | null {
  const m = /^\s*(?:https?:\/\/)?((?:[\p{L}\p{N}-]{1,63}\.)+\p{L}{2,24})(?=[/:?#\s]|$)/iu.exec(text)
  if (!m) return null
  try {
    return new URL(`https://${m[1]}`).host.replace(/^www\./, '')
  } catch {
    return null
  }
}

function linkNode(url: string, children: Inline[]): Inline {
  const claimed = claimedHost(plainInline(children))
  const host = new URL(url).host
  return { type: 'link', url, host: claimed && claimed !== host.replace(/^www\./, '') ? host : null, children }
}

export function parseInline(s: string, depth = 0, inLink = false): Inline[] {
  if (depth >= MAX_DEPTH) return s ? [{ type: 'text', text: s }] : []
  const out: Inline[] = []
  const spans = codeSpans(s)

  // Где заканчивается каждый участок кода и какая «]» закрывает каждую «[».
  const masked = new Uint8Array(s.length)
  for (const [from, to] of spans) masked.fill(1, from, to)
  const brackets = new Map<number, number>()
  const stack: number[] = []
  for (let i = 0; i < s.length; i++) {
    if (masked[i]) continue
    if (s[i] === '\\') {
      i++
    } else if (s[i] === '[') stack.push(i)
    else if (s[i] === ']') {
      const open = stack.pop()
      if (open !== undefined) brackets.set(open, i)
    }
  }

  /** Маркеры, для которых дальше по строке пары уже точно нет. */
  const missing = new Set<string>()
  const findCloser = (marker: string, from: number): number => {
    if (missing.has(marker)) return -1
    const c = marker[0]
    const m = marker.length
    for (let i = s.indexOf(c, from); i !== -1; ) {
      const n = runLength(s, i)
      const fits = m === 1 ? n === 1 || n === 3 : n >= m && n <= 3
      const at = i + n - m
      if (
        fits &&
        at > from &&
        !masked[i] &&
        !isSpace(s[i - 1]) &&
        s[i - 1] !== '\\' &&
        (c !== '_' || !isWord(s[i + n]))
      ) {
        return at
      }
      i = s.indexOf(c, i + n)
    }
    missing.add(marker)
    return -1
  }

  let i = 0
  while (i < s.length) {
    const c = s[i]
    const plain = matchAt(PLAIN, s, i)
    if (plain) {
      pushText(out, plain[0])
      i += plain[0].length
      continue
    }
    if (c === '\n') {
      out.push({ type: 'br' })
      i++
      continue
    }
    if (c === '\\' && s[i + 1] && PUNCT.test(s[i + 1])) {
      pushText(out, s[i + 1])
      i += 2
      continue
    }
    if (c === '`') {
      const n = runLength(s, i)
      const end = spans.get(i)
      if (end === undefined) {
        pushText(out, s.slice(i, i + n))
        i += n
      } else {
        const code = s.slice(i + n, end - n).replace(/\n/g, ' ')
        out.push({ type: 'code', text: /^ .*[^ ].* $/.test(code) ? code.slice(1, -1) : code })
        i = end
      }
      continue
    }
    if (c === '*' || c === '_' || c === '~') {
      const n = runLength(s, i)
      const opens = n <= 3 && !isSpace(s[i + n]) && (c !== '_' || !isWord(s[i - 1]))
      const sizes = c === '~' ? (n === 2 ? [2] : []) : [3, 2, 1].filter((m) => m <= n)
      let done = false
      for (const m of opens ? sizes : []) {
        const end = findCloser(c.repeat(m), i + m)
        if (end === -1) continue
        const children = parseInline(s.slice(i + m, end), depth + 1, inLink)
        if (c === '~') out.push({ type: 'del', children })
        else if (m === 1) out.push({ type: 'em', children })
        else out.push({ type: 'strong', children: m === 2 ? children : [{ type: 'em', children }] })
        i = end + m
        done = true
        break
      }
      if (!done) {
        pushText(out, s.slice(i, i + n))
        i += n
      }
      continue
    }
    const image = c === '!' && s[i + 1] === '['
    if (c === '[' || image) {
      const open = image ? i + 1 : i
      const close = brackets.get(open)
      const dest = close !== undefined && s[close + 1] === '(' ? destination(s, close + 1) : null
      if (close !== undefined && dest) {
        const label = s.slice(open + 1, close)
        const url = safeUrl(dest.url)
        if (image) {
          // Картинку не загружаем: вместо неё ссылка с её описанием.
          const alt: Inline[] = [{ type: 'text', text: label || 'Картинка' }]
          if (url && !inLink) out.push(linkNode(url, alt))
          else pushText(out, label)
        } else {
          const children = parseInline(label, depth + 1, true)
          if (url && !inLink && children.length) out.push(linkNode(url, children))
          else for (const child of children) child.type === 'text' ? pushText(out, child.text) : out.push(child)
        }
        i = dest.end
        continue
      }
      pushText(out, image ? '![' : '[')
      i = open + 1
      continue
    }
    if (c === '<') {
      const br = matchAt(BR, s, i)
      if (br) {
        out.push({ type: 'br' })
        i += br[0].length
        continue
      }
      const angle = matchAt(ANGLE_URL, s, i)
      const url = angle && !inLink ? safeUrl(angle[1]) : null
      if (angle && url) {
        out.push(linkNode(url, [{ type: 'text', text: angle[1] }]))
        i += angle[0].length
        continue
      }
    }
    if (c === 'h' && !inLink && !isWord(s[i - 1])) {
      const m = matchAt(BARE_URL, s, i)
      if (m) {
        const raw = trimUrl(m[0])
        const url = safeUrl(raw)
        if (url) out.push(linkNode(url, [{ type: 'text', text: raw }]))
        else pushText(out, raw)
        i += raw.length
        continue
      }
    }
    pushText(out, c)
    i++
  }
  return out
}

/** Знаки препинания после адреса в тексте к нему не относятся. */
function trimUrl(raw: string): string {
  let end = raw.length
  while (end > 8) {
    const c = raw[end - 1]
    if (/[.,;:!?*_~\]]/.test(c)) end--
    else if (c === ')' && !raw.slice(0, end).includes('(')) end--
    else break
  }
  return raw.slice(0, end)
}

/** Адрес в скобках после «]»: (адрес "подсказка"). `open` указывает на «(». */
function destination(s: string, open: number): { url: string; end: number } | null {
  let level = 0
  const limit = Math.min(s.length, open + MAX_URL + 200)
  for (let i = open; i < limit; i++) {
    const c = s[i]
    if (c === '\\') i++
    else if (c === '(') level++
    else if (c === ')' && --level === 0) {
      const inner = s.slice(open + 1, i).trim()
      const url = inner.startsWith('<') ? inner.slice(1).split('>')[0] : inner.split(/\s+["'(]/)[0]
      return { url, end: i + 1 }
    }
  }
  return null
}

/* ---- Блоки ---- */

const FENCE = /^ {0,3}(`{3,}|~{3,})\s*([^\s`]*)/
const HEADING = /^ {0,3}(#{1,6})(?:\s+(.*))?$/
const HR = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/
const ITEM = /^( *)([-*+]|\d{1,9}[.)])( +|$)/
const QUOTE = /^ {0,3}> ?/

const isBlank = (line: string | undefined) => line === undefined || line.trim() === ''
const indentOf = (line: string) => line.length - line.trimStart().length

export function parseMarkdown(source: string): Block[] {
  return parseBlocks(source.replace(/\r\n?/g, '\n').replace(/\t/g, '    ').split('\n'), 0)
}

function parseBlocks(lines: string[], depth: number): Block[] {
  const out: Block[] = []
  if (depth >= MAX_DEPTH) {
    const text = lines.join('\n').trim()
    return text ? [{ type: 'paragraph', children: [{ type: 'text', text }] }] : []
  }
  let i = 0
  while (i < lines.length) {
    const line = lines[i]
    if (isBlank(line)) {
      i++
      continue
    }

    const fence = FENCE.exec(line)
    if (fence) {
      const indent = indentOf(line)
      const body: string[] = []
      i++
      // Незакрытый блок — обычное дело, пока ответ ещё идёт: всё до конца считаем кодом.
      while (i < lines.length && !isFenceEnd(lines[i], fence[1])) {
        body.push(lines[i].slice(Math.min(indent, indentOf(lines[i]))))
        i++
      }
      i++
      out.push({ type: 'code', lang: fence[2].slice(0, 24), text: body.join('\n') })
      continue
    }

    const heading = HEADING.exec(line)
    if (heading) {
      const text = (heading[2] ?? '').trimEnd().replace(/(^|\s)#+$/, '')
      out.push({ type: 'heading', level: heading[1].length, children: parseInline(text.trim()) })
      i++
      continue
    }

    if (HR.test(line)) {
      out.push({ type: 'hr' })
      i++
      continue
    }

    if (QUOTE.test(line)) {
      const body: string[] = []
      while (i < lines.length && QUOTE.test(lines[i])) body.push(lines[i++].replace(QUOTE, ''))
      out.push({ type: 'quote', children: parseBlocks(body, depth + 1) })
      continue
    }

    if (ITEM.test(line)) {
      const [list, next] = parseList(lines, i, depth)
      out.push(list)
      i = next
      continue
    }

    const align = line.includes('|') ? tableAlign(lines[i + 1]) : null
    if (align) {
      const head = splitRow(line)
      if (head.length === align.length) {
        const rows: Inline[][][] = []
        i += 2
        while (i < lines.length && !isBlank(lines[i]) && lines[i].includes('|')) {
          const cells = splitRow(lines[i++])
          rows.push(align.map((_, n) => parseInline(cells[n] ?? '')))
        }
        out.push({ type: 'table', align, head: head.map((c) => parseInline(c)), rows })
        continue
      }
    }

    const text = [line.trim()]
    i++
    while (i < lines.length && !startsBlock(lines, i)) text.push(lines[i++].trim())
    out.push({ type: 'paragraph', children: parseInline(text.join('\n')) })
  }
  return out
}

function isFenceEnd(line: string, open: string): boolean {
  const t = line.trim()
  return t.length >= open.length && t === open[0].repeat(t.length)
}

/** Прерывает ли строка текущий абзац. */
function startsBlock(lines: string[], i: number): boolean {
  const line = lines[i]
  return (
    isBlank(line) ||
    FENCE.test(line) ||
    HEADING.test(line) ||
    HR.test(line) ||
    QUOTE.test(line) ||
    ITEM.test(line) ||
    (line.includes('|') && tableAlign(lines[i + 1]) !== null)
  )
}

function parseList(lines: string[], start: number, depth: number): [Block, number] {
  const first = ITEM.exec(lines[start])!
  const base = first[1].length
  const ordered = /\d/.test(first[2])
  const items: Block[][] = []
  let i = start
  while (i < lines.length) {
    const m = ITEM.exec(lines[i])
    if (!m || m[1].length > base + 3 || m[1].length < base || /\d/.test(m[2]) !== ordered || HR.test(lines[i])) break
    const width = m[1].length + m[2].length + 1
    const body = [lines[i].slice(width)]
    i++
    while (i < lines.length) {
      const line = lines[i]
      if (isBlank(line)) {
        // Пустая строка остаётся внутри пункта, только если дальше идёт его продолжение.
        let next = i + 1
        while (next < lines.length && isBlank(lines[next])) next++
        if (next >= lines.length || indentOf(lines[next]) < base + 2) break
        for (; i < next; i++) body.push('')
        continue
      }
      const indent = indentOf(line)
      // Вложенный пункт с любым отступом больше исходного; иначе новый блок закрывает пункт.
      if (indent < base + 2 && startsBlock(lines, i)) break
      body.push(line.slice(Math.min(width, indent)))
      i++
    }
    items.push(parseBlocks(body, depth + 1))
    // Пустые строки между пунктами одного списка.
    let next = i
    while (next < lines.length && isBlank(lines[next])) next++
    if (next < lines.length && ITEM.test(lines[next])) i = next
  }
  return [{ type: 'list', ordered, start: ordered ? Number.parseInt(first[2], 10) : 1, items }, i]
}

function splitRow(line: string): string[] {
  const s = line.trim()
  const cells: string[] = []
  const masked = codeSpans(s)
  let cell = ''
  for (let i = 0; i < s.length; i++) {
    const end = masked.get(i)
    if (end !== undefined) {
      cell += s.slice(i, end)
      i = end - 1
    } else if (s[i] === '\\' && s[i + 1] === '|') {
      cell += '|'
      i++
    } else if (s[i] === '|') {
      cells.push(cell.trim())
      cell = ''
    } else cell += s[i]
  }
  cells.push(cell.trim())
  if (s.startsWith('|')) cells.shift()
  if (cells.length > 1 && s.endsWith('|') && !cells[cells.length - 1]) cells.pop()
  return cells
}

function tableAlign(line: string | undefined): Align[] | null {
  if (!line || !line.includes('-') || !/^[\s|:-]+$/.test(line)) return null
  const cells = splitRow(line)
  if (!cells.every((c) => /^:?-+:?$/.test(c))) return null
  return cells.map((c) => {
    const left = c.startsWith(':')
    const right = c.endsWith(':')
    return left && right ? 'center' : right ? 'right' : left ? 'left' : null
  })
}

/* ---- Текст без разметки: для программ экранного доступа ---- */

export function plainInline(nodes: Inline[]): string {
  return nodes
    .map((n) => {
      if (n.type === 'text' || n.type === 'code') return n.text
      return n.type === 'br' ? ' ' : plainInline(n.children)
    })
    .join('')
}

export function plainText(blocks: Block[]): string {
  return blocks
    .map((b): string => {
      switch (b.type) {
        case 'heading':
        case 'paragraph':
          return plainInline(b.children)
        case 'code':
          return 'Блок кода.'
        case 'list':
          return b.items.map(plainText).join('. ')
        case 'quote':
          return plainText(b.children)
        case 'table':
          return `Таблица, строк: ${b.rows.length}.`
        case 'hr':
          return ''
      }
    })
    .filter(Boolean)
    .join('\n')
}
