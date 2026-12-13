import type { Tarea, TipoTarea } from '../../types'
import { corto, describir, texto } from './datos'

// Las tareas en segundo plano de la sesión: comandos, agentes, monitores y flujos que siguen
// corriendo después de que la herramienta respondió. Empiezan en el resultado de la herramienta
// y terminan con el aviso <task-notification> que llega a la sesión (o con TaskStop).

/** Máximo de tareas que se recuerdan: si un aviso de fin se pierde, no crece sin límite. */
export const MAX_TAREAS = 20
const LARGO_TAREA = 24

const TIPO: Record<string, TipoTarea> = {
  Bash: 'shell',
  PowerShell: 'shell',
  Agent: 'agente',
  Monitor: 'monitor',
  Workflow: 'flujo',
}

/** La tarea que dejó una llamada que pasó a segundo plano, o null si no dejó ninguna. */
export function tareaLanzada(
  herramienta: string,
  args: Record<string, unknown>,
  resultado: unknown,
  ahora: number,
): Tarea | null {
  const tipo = TIPO[herramienta]
  if (tipo === undefined || typeof resultado !== 'object' || resultado === null) return null
  const r = resultado as Record<string, unknown>
  const id =
    texto(r.backgroundTaskId) ??
    (r.status === 'async_launched' || r.status === 'remote_launched' ? (texto(r.agentId) ?? texto(r.taskId)) : undefined) ??
    (tipo === 'monitor' ? texto(r.taskId) : undefined)
  if (id === undefined) return null
  const nombre = texto(args.description) ?? texto(r.description) ?? describir(herramienta, args)
  return { id, tipo, texto: corto(nombre, LARGO_TAREA), desde: ahora }
}

/** El id de la tarea que avisa que terminó, leído del <task-notification> que llega a la sesión. */
export function tareaTerminada(aviso: string): string | null {
  const m = /<task-id>\s*([^<\s]+)\s*<\/task-id>/.exec(aviso)
  return m === null ? null : m[1]
}

/** Agrega una tarea (sin repetir id) y quita las más viejas por encima del máximo. */
export function sumarTarea(lista: readonly Tarea[], t: Tarea): readonly Tarea[] {
  return [...lista.filter(x => x.id !== t.id), t].slice(-MAX_TAREAS)
}

export function quitarTarea(lista: readonly Tarea[], id: string): readonly Tarea[] {
  return lista.filter(x => x.id !== id)
}

/** Cuánto lleva corriendo: «<1m», «3m», «1h20m». */
export function transcurrido(desde: number, ahora: number): string {
  const s = Math.max(0, Math.floor((ahora - desde) / 1000))
  if (s < 60) return '<1m' // la consola se redibuja cada medio minuto: los segundos no servirían
  const m = Math.floor(s / 60)
  if (m < 60) return `${m}m`
  return `${Math.floor(m / 60)}h${String(m % 60).padStart(2, '0')}m`
}
