import { visibleText } from '../text'

/** Извлекаем только подписанные величины и отдельные цены, без догадок по соседним строкам. */
export function facts(text: string) {
  const fields = new Map<string, { label: string; value: string }>()
  const lines = text.slice(0, 24000).split(/\r?\n/).map(line => line.trim()).filter(Boolean)
  for (const line of lines) {
    if (line.length > 220) continue
    const entry = /^([\p{L}][^:\t]{0,43}?)(?:\s*[:\t]\s*|\s+[—–]\s+)(.+)$/u.exec(line)
    const price = /^(?:(?:CHF|EUR|USD|RUB|[€$₽£])\s*[\d.,   ]+|[\d.,   ]+\s*(?:CHF|EUR|USD|RUB|руб\.?|[€$₽£]))$/i.test(line)
    if (!entry && !price) continue
    const label = entry?.[1].trim() ?? 'Цена'
    const key = label.toLowerCase().replace(/\s+/g, ' ')
    if (!fields.has(key)) fields.set(key, { label: visibleText(label), value: visibleText(entry?.[2] ?? line) })
  }
  return { fields, excerpt: visibleText(lines.join(' ').slice(0, 360)) }
}

export function compare(left: string, right: string) {
  const a = facts(left)
  const b = facts(right)
  const rows = []
  for (const [key, field] of a.fields) {
    const other = b.fields.get(key)
    if (other) rows.push({ label: field.label, left: field.value, right: other.value })
    if (rows.length === 20) break
  }
  return rows.length ? rows : [{ label: 'Фрагменты страниц', left: a.excerpt, right: b.excerpt }]
}
