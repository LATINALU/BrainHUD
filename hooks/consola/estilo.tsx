import type { EngineInterface } from 'claude-code'

import type { Estilo } from '../../types'

// El estilo de la consola. Powerline (segmentos de color, separadores e íconos) solo donde se ve:
// una Nerd Font instalada (BrainHUD trae una: `brainhud dependencias --instalar`) y una terminal
// moderna. La consola clásica de Windows no dibuja esos íconos: ahí va el estilo simple.
// BRAINHUD_CONSOLA=powerline|simple lo fuerza.

/** Íconos de la Nerd Font (puntos de código de nerdfonts.com/cheat-sheet). */
export const ICONO = {
  cerebro: '\u{F09D1}',
  carpeta: '\u{F07B}',
  rama: '\u{E0A0}',
  fuego: '\u{F06D}',
  nieve: '\u{F2DC}',
  robot: '\u{F06A9}',
  rayo: '\u{F0E7}',
  reloj: '\u{F017}',
  semana: '\u{F073}',
  dinero: '\u{F155}',
  terminal: '\u{F120}',
  ojo: '\u{F06E}',
  flujo: '\u{F0E8}',
  espera: '\u{F252}',
} as const

const SEPARADOR = '\u{E0B0}'

/** Una variable de entorno que no se pudo leer cuenta como ausente. */
async function seguro(lectura: Promise<string | undefined>): Promise<string | undefined> {
  try {
    return await lectura
  } catch {
    return undefined
  }
}

/** Fuera de Windows se supone moderna; en Windows, solo si alguna terminal moderna dejó su marca. */
async function terminalModerna($: EngineInterface): Promise<boolean> {
  if ((await seguro($.env.get('OS'))) !== 'Windows_NT') return true
  const marcas = await Promise.all([
    seguro($.env.get('WT_SESSION')),
    seguro($.env.get('TERM_PROGRAM')),
    seguro($.env.get('WEZTERM_PANE')),
    seguro($.env.get('ALACRITTY_WINDOW_ID')),
  ])
  return marcas.some(m => m !== undefined)
}

function esNerdFont(nombre: string): boolean {
  const n = nombre.toLowerCase().replace(/[\s_-]/g, '')
  return n.includes('nerdfont') && /\.(ttf|otf)$/.test(n)
}

/** Busca una Nerd Font en la carpeta y, si hace falta, un nivel más adentro. */
async function hayEn($: EngineInterface, carpeta: string, adentro: boolean): Promise<boolean> {
  try {
    const entradas = await $.fs.list(carpeta)
    if (entradas.some(e => e.kind === 'file' && esNerdFont(e.name))) return true
    if (!adentro) return false
    for (const e of entradas.filter(x => x.kind === 'dir')) {
      if (await hayEn($, `${carpeta}/${e.name}`, false)) return true
    }
    return false
  } catch {
    return false
  }
}

async function hayNerdFont($: EngineInterface): Promise<boolean> {
  const local = await seguro($.env.get('LOCALAPPDATA'))
  const windir = await seguro($.env.get('WINDIR'))
  const casa = (await seguro($.env.get('HOME'))) ?? (await seguro($.env.get('USERPROFILE')))
  const carpetas = [
    local && `${local}/Microsoft/Windows/Fonts`,
    windir && `${windir}/Fonts`,
    casa && `${casa}/Library/Fonts`,
    casa && `${casa}/.local/share/fonts`,
    '/Library/Fonts',
    '/usr/share/fonts',
  ].filter((c): c is string => typeof c === 'string' && c !== '')
  for (const c of carpetas) {
    if (await hayEn($, c, true)) return true
  }
  return false
}

export async function detectarEstilo($: EngineInterface): Promise<Estilo> {
  const forzado = (await seguro($.env.get('BRAINHUD_CONSOLA')))?.toLowerCase()
  if (forzado === 'powerline' || forzado === 'simple') return forzado
  if (!(await terminalModerna($))) return 'simple'
  return (await hayNerdFont($)) ? 'powerline' : 'simple'
}

/** Un tramo de la tira powerline. */
export type Segmento = { fondo: string; tinta: string; texto: string }

type TextoUi = ReturnType<EngineInterface['ui']['resolve']>['Text']

/** Dibuja los segmentos unidos por separadores (la punta toma el color del tramo que termina). */
export function tira(Text: TextoUi, segmentos: readonly Segmento[]): JSX.Element {
  return (
    <Text>
      {segmentos.map((s, i) => {
        const siguiente = segmentos[i + 1]
        return (
          <Text key={String(i)}>
            <Text backgroundColor={s.fondo} color={s.tinta}>
              {` ${s.texto} `}
            </Text>
            <Text color={s.fondo} backgroundColor={siguiente?.fondo}>
              {SEPARADOR}
            </Text>
          </Text>
        )
      })}
    </Text>
  )
}
