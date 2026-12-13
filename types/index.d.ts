/** De qué tipo fue una acción: decide el color de su neurona. */
export type Clase = 'memoria' | 'leer' | 'editar' | 'shell' | 'agente' | 'mcp' | 'otra' | 'error'

/** Lo que la consola cuenta en la sesión. */
export type Cuentas = { acciones: number; memoria: number; recuerdos: number }

/** Lo que se está haciendo en este momento. */
export type Ahora = { clase: Clase; texto: string } | null

/** Dónde trabaja la sesión. */
export type Lugar = { carpeta: string; rama: string | null }

/** Cómo se dibuja: con íconos y segmentos (Nerd Font en una terminal que la muestra) o simple. */
export type Estilo = 'powerline' | 'simple'

/** Qué clase de trabajo sigue corriendo en segundo plano. */
export type TipoTarea = 'shell' | 'agente' | 'monitor' | 'flujo'

/** Una tarea en segundo plano: su id (el del aviso de fin), qué es y desde cuándo (ms). */
export type Tarea = { id: string; tipo: TipoTarea; texto: string; desde: number }

declare module 'claude-code' {
  interface PluginState {
    brainhud: {
      /** Las últimas acciones, la más nueva al final. */
      pulsos: readonly Clase[]
      cuentas: Cuentas
      /** La acción en curso. */
      ahora: Ahora
      /** Subagentes trabajando ahora mismo. */
      agentes: number
      /** Archivos editados en la sesión. */
      archivos: readonly string[]
      /** Acciones por tipo. */
      tipos: Partial<Record<Clase, number>>
      /** Si ya se avisó que la mente (el contexto) está llena. */
      avisado: boolean
      /** El proyecto y su rama de git. */
      lugar: Lugar | null
      /** Sube cada medio minuto para redibujar la cuenta atrás del caché. */
      tic: number
      estilo: Estilo
      /** Las tareas en segundo plano que siguen corriendo, la más nueva al final. */
      tareas: readonly Tarea[]
    }
  }
}
