<script lang="ts">
  /*
   * Окно браузера с тем, что рисуется в полосе и под ней. Пунктиром отмечено место, где
   * кончается служебная вьюшка: всё ниже ядру придётся показывать отдельно.
   */
  import BrowserChrome from '../../chrome/BrowserChrome.svelte'
  import { FakeEngine, scenario } from '../../chrome/preview/fakeEngine.svelte'
  import { TabsModel } from '../../chrome/preview/model.svelte'
  import DownloadsButton from '../../downloads/DownloadsButton.svelte'
  import DownloadsPopover from '../../downloads/DownloadsPopover.svelte'
  import CaptureMark from '../../permissions/CaptureMark.svelte'
  import PermissionPrompt from '../../permissions/PermissionPrompt.svelte'
  import type { PermissionKind, PermissionRequest } from '../../permissions/types'
  import { announce, type Suggestion } from '../../suggest/suggest'
  import SuggestionList from '../../suggest/SuggestionList.svelte'
  import BookmarkPopover from '../BookmarkPopover.svelte'
  import { buildTree, folderOptions } from '../tree'
  import type { FakeLibrary } from './fakeLibrary.svelte'

  let { fake, state: name }: { fake: FakeLibrary; state: string } = $props()
  const params = new URLSearchParams(location.hash.split('?')[1] ?? '')

  const s = scenario('default')
  const engine = new FakeEngine(new TabsModel(s.tabs, s.groups, s.tabs[s.activeIndex].id))
  const model = engine.model
  const active = model.active!

  const host = params.get('host') ?? 'meet.aurora-travel.com'
  const KINDS: Record<string, PermissionKind[]> = {
    camera: ['camera', 'microphone'],
    location: ['location'],
    notifications: ['notifications'],
  }
  // svelte-ignore state_referenced_locally
  let request = $state<PermissionRequest | null>(KINDS[name] ? { id: 'r1', host, kinds: KINDS[name] } : null)
  // svelte-ignore state_referenced_locally
  let capture = $state(name === 'capture' ? { camera: true, microphone: true } : null)
  // svelte-ignore state_referenced_locally
  if (name === 'capture') {
    model.update(active.id, { capturing: true })
    model.update(model.tabs[0].id, { capturing: true })
  }
  // svelte-ignore state_referenced_locally
  let open = $state<'downloads' | 'bookmark' | null>(name === 'downloads' || name === 'bookmark' ? name : null)

  // svelte-ignore state_referenced_locally
  const suggesting = name === 'suggest'
  const query = params.get('q') ?? 'сев'
  const ITEMS: Suggestion[] = [
    { id: '1', kind: 'search', title: 'северное сияние', url: '', favicon: null },
    { id: '2', kind: 'tab', title: 'Aurora — путешествия на север', url: 'https://www.aurora-travel.com/tours/lofoten', favicon: null },
    { id: '3', kind: 'bookmark', title: 'Север: что взять с собой в поход зимой, полный список вещей и советы', url: 'https://notes.example.org/north', favicon: null },
    { id: '4', kind: 'history', title: 'Погода в Северодвинске', url: 'https://weather.example.net/severodvinsk?units=metric&days=14', favicon: null },
    { id: '5', kind: 'history', title: '', url: 'https://sever.example.com/', favicon: null },
    { id: '6', kind: 'search', title: 'северус снейп', url: '', favicon: null },
    { id: '7', kind: 'history', title: 'Карты — маршрут', url: 'https://maps.example.com/route?to=север', favicon: null },
    { id: '8', kind: 'search', title: 'северная звезда', url: '', favicon: null },
  ]
  let selected = $state(Number(params.get('selected') ?? 1))

  let last = $state('')
</script>

<svelte:window
  onkeydown={(e) => {
    if (!suggesting || (e.key !== 'ArrowDown' && e.key !== 'ArrowUp')) return
    e.preventDefault()
    // Через «ничего не выбрано»: там возвращается то, что набрал пользователь.
    const size = ITEMS.length + 1
    selected = ((selected + 1 + (e.key === 'ArrowDown' ? 1 : -1) + size) % size) - 1
  }}
/>

{#snippet prompt()}
  {#if request}
    <PermissionPrompt
      {request}
      ondecide={(_, decision) => {
        last = decision
        if (decision !== 'deny' && request!.kinds[0] === 'camera') {
          capture = { camera: true, microphone: true }
          model.update(active.id, { capturing: true })
        }
        request = null
      }}
    />
  {/if}
{/snippet}
{#snippet marks()}
  {#if capture}<CaptureMark {...capture} onclick={() => (last = 'системное меню камеры')} />{/if}
{/snippet}
{#snippet tools()}
  {#if fake.downloads.length && name !== 'plain'}
    <DownloadsButton
      list={fake.downloads}
      expanded={open === 'downloads'}
      onclick={() => (open = open === 'downloads' ? null : 'downloads')}
    />
  {/if}
{/snippet}

<div class="window">
  <BrowserChrome
    tabs={model.tabs}
    groups={model.groups}
    activeId={model.activeId}
    layout="horizontal"
    sidebarCollapsed={false}
    actions={{
      ...engine.actions,
      onbookmark: () => {
        model.update(active.id, { bookmarked: true })
        open = 'bookmark'
      },
    }}
    nav={{ prompt: request ? prompt : undefined, marks, tools }}
  >
    {#snippet page()}
      <div class="site">Страница сайта. Полоса интерфейса кончается пунктиром.</div>
    {/snippet}
  </BrowserChrome>
  <div class="edge" aria-hidden="true"></div>

  {#if open === 'downloads'}
    <div class="below right"><DownloadsPopover list={fake.downloads} actions={fake.actions.downloads} onall={() => (last = 'encrypt://downloads')} /></div>
  {:else if open === 'bookmark'}
    <div class="below right">
      <BookmarkPopover
        draft={{ id: 'x', parent: 'project', title: active.title, url: active.url }}
        folders={folderOptions(buildTree(fake.bookmarks))}
        onsave={() => (open = null)}
        onremove={() => {
          model.update(active.id, { bookmarked: false })
          open = null
        }}
        onclose={() => (open = null)}
      />
    </div>
  {:else if suggesting}
    <div class="below field">
      <SuggestionList items={ITEMS} {query} {selected} engine="Google" onpick={(item) => (last = item.title)} />
    </div>
    <span class="sr-only" role="status">{selected >= 0 ? announce(ITEMS[selected], selected, ITEMS.length) : ''}</span>
  {/if}
</div>
<output>{last}</output>

<style>
  .window {
    position: relative;
    height: calc(100% - 24px);
    overflow: hidden;
  }

  .site {
    padding: var(--space-10);
    color: var(--text-muted);
  }

  .edge {
    position: absolute;
    top: 81px;
    right: 0;
    left: 0;
    border-top: 1px dashed var(--border-strong);
  }

  .below {
    position: absolute;
    top: 80px;
    max-width: calc(100% - 16px);
  }

  .right {
    right: 8px;
  }

  /* Под адресной строкой: слева три кнопки, справа загрузки. */
  .field {
    right: 44px;
    left: 104px;
  }

  output {
    display: block;
    height: 24px;
    padding: 0 var(--space-4);
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .sr-only {
    position: absolute;
    clip-path: inset(50%);
  }
</style>
