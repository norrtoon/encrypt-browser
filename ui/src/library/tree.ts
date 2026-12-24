/** Дерево закладок из плоского списка. */
import type { Bookmark } from './types'

export type Tree = ReadonlyMap<string | null, readonly Bookmark[]>

export function buildTree(list: readonly Bookmark[]): Tree {
  const tree = new Map<string | null, Bookmark[]>()
  for (const b of list) {
    const siblings = tree.get(b.parent)
    if (siblings) siblings.push(b)
    else tree.set(b.parent, [b])
  }
  return tree
}

/** Папки от верхней до самой `id`. */
export function pathTo(byId: ReadonlyMap<string, Bookmark>, id: string | null): Bookmark[] {
  const path: Bookmark[] = []
  for (let b = id === null ? undefined : byId.get(id); b && !path.includes(b); b = b.parent === null ? undefined : byId.get(b.parent))
    path.unshift(b)
  return path
}

/** Сколько закладок внутри, со всеми вложенными папками. */
export function linksIn(tree: Tree, id: string): number {
  let n = 0
  for (const b of tree.get(id) ?? []) n += b.url === null ? linksIn(tree, b.id) : 1
  return n
}

export interface FolderOption {
  id: string | null
  title: string
  depth: number
}

/** Папки для выбора места. `except` — переносимая папка: внутрь себя её не положить. */
export function folderOptions(tree: Tree, except: string | null = null): FolderOption[] {
  const out: FolderOption[] = [{ id: null, title: 'Закладки', depth: 0 }]
  const walk = (parent: string | null, depth: number) => {
    for (const b of tree.get(parent) ?? []) {
      if (b.url !== null || b.id === except) continue
      out.push({ id: b.id, title: b.title, depth })
      walk(b.id, depth + 1)
    }
  }
  walk(null, 1)
  return out
}

const words = (text: string) => text.toLowerCase().replaceAll('ё', 'е').split(/\s+/).filter(Boolean)

/** Все слова запроса есть в названии или адресе. Папки ищутся по названию. */
export function searchBookmarks(list: readonly Bookmark[], query: string): Bookmark[] {
  const wanted = words(query)
  return list.filter((b) => {
    const text = `${b.title} ${b.url ?? ''}`.toLowerCase().replaceAll('ё', 'е')
    return wanted.every((w) => text.includes(w))
  })
}

/** Адрес закладки из поля: домен без схемы становится https. null — не адрес. */
export function bookmarkUrl(input: string): string | null {
  const text = input.trim()
  if (!text || /\s/.test(text)) return null
  const url = /^[a-z][a-z\d+.-]*:\/\//i.test(text) ? text : `https://${text}`
  if (!URL.canParse(url)) return null
  const u = new URL(url)
  const site = u.protocol === 'https:' || u.protocol === 'http:'
  return site && (u.host.includes('.') || u.hostname === 'localhost') && !u.username && !u.password ? u.href : null
}
