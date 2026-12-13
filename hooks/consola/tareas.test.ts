import { expect, test } from 'claude-code/testing'

import { MAX_TAREAS, quitarTarea, sumarTarea, tareaLanzada, tareaTerminada, transcurrido } from './tareas'

const T0 = 1_000_000

test('un comando en segundo plano se anota con su id y su descripción', async () => {
  const t = tareaLanzada('Bash', { command: 'python largo.py', description: 'Pulir las voces', run_in_background: true }, { backgroundTaskId: 'b69', stdout: '' }, T0)
  expect(t).toEqual({ id: 'b69', tipo: 'shell', texto: 'Pulir las voces', desde: T0 })
})

test('un comando que terminó en primer plano no deja tarea', async () => {
  expect(tareaLanzada('Bash', { command: 'ls' }, { stdout: 'a', interrupted: false }, T0)).toBe(null)
})

test('un agente lanzado en segundo plano se anota con su agentId', async () => {
  const t = tareaLanzada('Agent', { description: 'Revisar el código', prompt: '…' }, { status: 'async_launched', agentId: 'a1', description: 'Revisar el código' }, T0)
  expect(t?.id).toBe('a1')
  expect(t?.tipo).toBe('agente')
})

test('un monitor y un flujo se anotan con su taskId', async () => {
  expect(tareaLanzada('Monitor', { description: 'CI' }, { taskId: 'm1' }, T0)?.tipo).toBe('monitor')
  expect(tareaLanzada('Workflow', {}, { status: 'async_launched', taskId: 'w1' }, T0)?.tipo).toBe('flujo')
})

test('otras herramientas y resultados vacíos no dejan tarea', async () => {
  expect(tareaLanzada('Read', { file_path: 'a' }, { backgroundTaskId: 'x' }, T0)).toBe(null)
  expect(tareaLanzada('Bash', {}, undefined, T0)).toBe(null)
})

test('el aviso de fin da el id de la tarea', async () => {
  const aviso = '<task-notification>\n<task-id>b69</task-id>\n<status>completed</status>\n</task-notification>'
  expect(tareaTerminada(aviso)).toBe('b69')
  expect(tareaTerminada('un mensaje cualquiera')).toBe(null)
})

test('sumar no repite ids, quitar saca la tarea y la lista tiene tope', async () => {
  const a = { id: 'a', tipo: 'shell', texto: 'a', desde: T0 } as const
  const b = { id: 'b', tipo: 'agente', texto: 'b', desde: T0 } as const
  const dos = sumarTarea(sumarTarea([a], b), a)
  expect(dos.map(t => t.id)).toEqual(['b', 'a'])
  expect(quitarTarea(dos, 'b').map(t => t.id)).toEqual(['a'])
  let muchas: ReturnType<typeof sumarTarea> = []
  for (let i = 0; i < MAX_TAREAS + 5; i++) muchas = sumarTarea(muchas, { ...a, id: String(i) })
  expect(muchas.length).toBe(MAX_TAREAS)
  expect(muchas[0].id).toBe('5')
})

test('el tiempo corriendo se muestra en minutos y horas', async () => {
  expect(transcurrido(T0, T0 + 20_000)).toBe('<1m')
  expect(transcurrido(T0, T0 + 3 * 60_000)).toBe('3m')
  expect(transcurrido(T0, T0 + 80 * 60_000)).toBe('1h20m')
})
