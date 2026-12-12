/** One line of the pane: what it says, and what picking it shows. */
export type Row = {
  key: string
  section: 'Needs you' | 'Moves' | 'This machine' | 'This session'
  label: string
  /** An id `forge explain` takes, when the row is about one item. */
  explain?: string
  /** The text shown when it has no id. */
  detail?: string
  /** The sentence the person can give Claude. */
  tell?: string
  /** The command the person runs. */
  run?: string
}

/** What the pane shows: the list, a row opened, or why it has nothing. */
export type View =
  | { mode: 'list' }
  | { mode: 'detail'; row: Row; text: string }

export type Loaded = { rows: Row[]; headline: string; error?: string }

declare module 'claude-code' {
  interface PluginState {
    forge: { view: Shaped<View>; loaded: Shaped<Loaded> }
  }
}
