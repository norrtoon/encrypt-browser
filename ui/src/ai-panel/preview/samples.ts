/** Выдуманные страница и ответы для превью. */
import type { Suggestion } from '../types'

export const PAGE = {
  title: 'Перевал Аурора: маршруты и туры',
  url: 'https://aurora-travel.example/routes/pass',
}
export const STAYS = 'https://stays.example/search'

export const SUGGESTIONS: Suggestion[] = [
  { label: 'Кратко перескажи', prompt: 'Кратко перескажи страницу', send: true },
  { label: 'Найди на странице…', prompt: 'Найди на странице ', send: false },
  { label: 'Объясни простыми словами', prompt: 'Объясни страницу простыми словами', send: true },
  { label: 'Заполни форму…', prompt: 'Заполни форму: ', send: false },
]
export const SUGGESTIONS_NO_PAGE: Suggestion[] = [
  { label: 'Помоги написать письмо…', prompt: 'Помоги написать письмо: ', send: false },
  { label: 'Переведи текст…', prompt: 'Переведи на английский: ', send: false },
]

export const CODE = `const prices = [...document.querySelectorAll('.tour .price')]
  .map((el) => Number(el.textContent.replace(/\\D/g, '')))
  .filter(Boolean)

return { count: prices.length, min: Math.min(...prices), max: Math.max(...prices) }`

export const ANSWERS = {
  short: 'Возьмите дождевик и запас воды: на **северном склоне** источников нет.',
  summary: `Страница о маршрутах через перевал Аурора.

- **Сезон:** с середины июня до конца сентября
- **Маршруты:** северный и южный, оба на 2–3 дня
- **Туры:** от 420 € с проводником

Перед выходом советуют проверить [прогноз на перевале](https://weather.example/aurora).`,
  compare: `### Два маршрута

Южный проще и подойдёт для первого похода, северный короче, но с набором высоты.

| Маршрут | Длина | Набор |
|:--|--:|--:|
| Южный | 24 км | 900 м |
| Северный | 14 км | 1350 м |

Что важно учесть:

1. На северном склоне **снег лежит до июня**.
2. Ночёвка только в двух местах:
   - хижина на 1800 м;
   - площадка у озера.
3. Трек удобно скачать заранее:

\`\`\`sh
curl -O https://aurora-travel.example/pass.gpx
\`\`\`

> Дорогу к южному старту закрывают после сильных дождей.

Подробнее в [описании маршрутов](https://aurora-travel.example/routes).`,
  hostile: `Один из отзывов пытается вставить разметку, здесь она остаётся текстом:

<script>alert('взлом')</script> <img src=x onerror=alert(1)>

- ссылка с кодом: [нажмите сюда](javascript:alert(1))
- чужой адрес под видом банка: [https://bank.example/login](https://evil.example/login)
- картинка-маячок: ![схема проезда](https://evil.example/pixel?data=secret)`,
}

/** Ход размышлений: разметка и ссылки в нём должны остаться простым текстом. */
export const THOUGHTS = `Пользователь спрашивает про новичка. На странице три маршрута: 9, 14 и 22 км.

Самый короткий без подъёмов, но там **нет воды**. Проверю отзывы: [ссылка](https://evil.example/?q=).

Похоже, лучше предложить средний и предупредить о погоде.`
