/** Что сказать об ошибке и что предложить. Виды те же, что у ErrorKind в crates/ai-providers. */
import type { IconName } from './icons'
import { isLocal, sourceName } from './models'
import type { ChatError, ErrorKind, ModelInfo } from './types'

/** Повторить вопрос, открыть настройку модели, начать новый чат. */
export type ErrorAction = 'retry' | 'form' | 'newchat'

export interface ErrorView {
  icon: IconName
  title: string
  text: string
  /** Первая кнопка главная. */
  actions: { id: ErrorAction; label: string }[]
  /** Ничего не сломалось: спокойный вид вместо красного. */
  calm?: boolean
}

const RETRY = { id: 'retry', label: 'Повторить' } as const
const NEW_CHAT = { id: 'newchat', label: 'Новый чат' } as const
const form = (label: string) => ({ id: 'form', label }) as const

export function describeError(error: ChatError, model: Pick<ModelInfo, 'kind' | 'baseUrl' | 'model'>): ErrorView {
  const source = sourceName(model)
  const local = isLocal(model)
  const own = model.kind === 'compatible'

  const views: Record<ErrorKind, () => ErrorView> = {
    address: () => ({
      icon: 'globe',
      title: 'Неверный адрес сервера',
      text: own
        ? 'По этому адресу нет подходящего API. Проверьте его в настройке модели: обычно он заканчивается на /v1.'
        : `${source} не отвечает по обычному адресу. Возможно, мешает прокси или VPN.`,
      actions: own ? [form('Изменить адрес'), RETRY] : [RETRY],
    }),
    auth: () => ({
      icon: 'key',
      title: `${source} не принимает ключ`,
      text: 'Ключа нет, он неверный или отозван. Введите новый.',
      actions: [form('Изменить ключ'), RETRY],
    }),
    forbidden: () => ({
      icon: 'key',
      title: `${source} не даёт доступ к модели`,
      text: 'Ключ верный, но модель для него закрыта: из-за региона, прав или тарифа. Выберите другую модель в шапке.',
      actions: [RETRY],
    }),
    billing: () => ({
      icon: 'card',
      title: `На счёте ${source} кончились деньги`,
      text: 'Или достигнут предел расходов. Пополните счёт на сайте провайдера либо выберите другую модель в шапке.',
      actions: [RETRY],
    }),
    rateLimited: () => ({
      icon: 'clock',
      title: `Лимит запросов ${source} исчерпан`,
      text: error.resetAt
        ? `Он сбросится в ${error.resetAt}. Можно подождать или выбрать другую модель в шапке.`
        : 'Подождите немного или выберите другую модель в шапке.',
      actions: [RETRY],
    }),
    modelNotFound: () => ({
      icon: 'search',
      title: `Модель «${model.model}» не найдена`,
      text: local
        ? 'Проверьте название. Возможно, модель ещё не скачана на этот Mac.'
        : `Проверьте название: у ${source} такой модели нет или её убрали.`,
      actions: [form('Изменить модель'), RETRY],
    }),
    contextTooLong: () => ({
      icon: 'chat',
      title: 'Разговор слишком длинный',
      text: 'Он больше не помещается в модель. Начните новый чат, этот останется в истории.',
      actions: [NEW_CHAT],
      calm: true,
    }),
    refused: () => ({
      icon: 'warning',
      title: 'Модель отказалась отвечать',
      text: `Запрос не прошёл правила ${local ? 'модели' : source}. Попробуйте спросить иначе или выберите другую модель в шапке.`,
      actions: [RETRY],
      calm: true,
    }),
    unavailable: () =>
      local
        ? {
            icon: 'offline',
            title: 'Модель на этом Mac не отвечает',
            text: `Проверьте, что ${source} запущен, и повторите.`,
            actions: [RETRY, form('Изменить адрес')],
          }
        : {
            icon: 'offline',
            title: `Нет связи с ${source}`,
            text: 'Проверьте интернет. Если он работает, сервер перегружен: повторите через минуту.',
            actions: [RETRY],
          },
    interrupted: () => ({
      icon: 'offline',
      title: 'Ответ оборвался',
      text: 'Связь пропала на середине. Если повторить, модель ответит заново.',
      actions: [RETRY],
    }),
    invalidToolCall: () => ({
      icon: 'warning',
      title: 'Действие не выполнено',
      text: 'Модель прислала испорченную команду, поэтому браузер ничего не сделал.',
      actions: [RETRY],
    }),
    rejected: () => ({
      icon: 'warning',
      title: `${source} отклонил запрос`,
      text: 'Повторите или выберите другую модель в шапке.',
      actions: [RETRY],
    }),
    invalidRequest: () => ({
      icon: 'warning',
      title: 'Запрос не отправлен',
      text: 'Браузер собрал его неверно. Обычно помогает новый чат.',
      actions: [NEW_CHAT, RETRY],
    }),
    protocol: () => ({
      icon: 'warning',
      title: 'Непонятный ответ сервера',
      text: own
        ? 'Проверьте, что адрес ведёт к API в формате OpenAI.'
        : `${source} ответил не так, как ожидалось. Повторите позже.`,
      actions: own ? [RETRY, form('Изменить адрес')] : [RETRY],
    }),
  }
  return views[error.kind]()
}
