import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { Loaded, Row, View } from '../types'

const PANE = 'forge'
const view = atom({ plugin: 'forge', key: 'view' } as const, { mode: 'list' } as View, { shape: 'view-1' })
const loaded = atom({ plugin: 'forge', key: 'loaded' } as const, { rows: [], headline: 'Reading Forge…' } as Loaded, {
  shape: 'loaded-1',
})

// The pane runs Forge for the person: an empty CLAUDECODE is no agent (11.30).
const AS_PERSON = { CLAUDECODE: '' }

type Note = { kind: string; about: string | null; text: string; next?: { by: 'claude' | 'person'; say: string } }
type Status = {
  forge?: { applied_with: string | null }
  progress?: { state: string; holds: boolean; why?: string }[]
  undecided?: string[]
  moves?: { id: string; from: string; to: string; state: string; why?: string }[]
  setups?: { open: { id: string; why: string }[] }
  tools?: { missing: { tool: string; unit: string; why: string }[] }
  notes?: Note[]
}

/** The rows, most pressing first: what needs the person, then moves, then this machine, then this session. */
function rows(s: Status): Row[] {
  const out: Row[] = []
  const notes = s.notes ?? []
  notes.forEach((n, i) => {
    if (!n.next) return
    out.push({
      key: `note-${i}`,
      section: 'Needs you',
      label: n.about ? `${n.about}: ${n.text}` : n.text,
      detail: n.about ? `${n.about}: ${n.text}` : n.text,
      tell: n.next.by === 'claude' ? n.next.say : undefined,
      run: n.next.by === 'person' ? n.next.say : undefined,
    })
  })
  const undecided = s.undecided ?? []
  if (undecided.length > 0) {
    out.push({
      key: 'undecided',
      section: 'Needs you',
      label: `${undecided.length} rules wait for your decision`,
      detail: `Undecided rules bind as project until you decide them:\n${undecided.map(id => `  ${id}`).join('\n')}`,
      run: 'forge apply',
    })
  }
  for (const setup of s.setups?.open ?? []) {
    out.push({ key: `setup-${setup.id}`, section: 'Needs you', label: `${setup.id}: ${setup.why}`, explain: setup.id, run: 'forge apply' })
  }
  for (const m of s.moves ?? []) {
    if (m.state !== 'open') continue
    const name = m.id.split('/').pop() ?? m.id
    out.push({
      key: `move-${m.id}`,
      section: 'Moves',
      label: `${m.from} → ${m.to}`,
      explain: m.id,
      tell: `move this project from ${m.from} to ${m.to} (claude-forge use ${name})`,
    })
  }
  for (const t of s.tools?.missing ?? []) {
    out.push({
      key: `tool-${t.tool}-${t.unit}`,
      section: 'This machine',
      label: `${t.tool}${t.unit ? ` in ${t.unit}` : ''}: ${t.why}`,
      detail: `${t.tool}${t.unit ? ` in ${t.unit}` : ''}: ${t.why}`,
    })
  }
  notes.forEach((n, i) => {
    if (n.next || n.kind === 'not-applicable') return
    out.push({
      key: `session-${i}`,
      section: 'This session',
      label: n.about ? `${n.about}: ${n.text}` : n.text,
      detail: n.about ? `${n.about}: ${n.text}` : n.text,
    })
  })
  return out
}

function headline(s: Status): string {
  const states = s.progress ?? []
  const holding = states.filter(p => p.holds).length
  return states.length ? `Recommended setup: ${holding} of ${states.length} hold` : 'Forge'
}

async function refresh($: EngineInterface) {
  try {
    const ran = await $.process.run(['claude-forge', 'status', '--json'], { env: AS_PERSON, timeoutMs: 60_000 })
    if (ran.exitCode !== 0) {
      await update($, loaded, () => ({ rows: [], headline: 'Forge', error: ran.stderr.trim() || `forge status exited ${ran.exitCode}` }))
      return
    }
    const status = JSON.parse(ran.stdout) as Status
    if (!status.forge?.applied_with) {
      await update($, loaded, () => ({ rows: [], headline: 'Forge', error: 'Forge is not applied here yet: run forge apply in a terminal.' }))
      return
    }
    await update($, loaded, () => ({ rows: rows(status), headline: headline(status) }))
  } catch (err) {
    await update($, loaded, () => ({ rows: [], headline: 'Forge', error: `claude-forge could not run: ${String(err)}` }))
  }
}

async function open($: EngineInterface, row: Row) {
  let text = row.detail ?? ''
  if (row.explain) {
    const ran = await $.process.run(['claude-forge', 'explain', row.explain], { env: AS_PERSON, timeoutMs: 60_000 })
    text = ran.exitCode === 0 ? ran.stdout.trimEnd() : ran.stderr.trim()
  }
  await update($, view, () => ({ mode: 'detail', row, text }) as View)
}


export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'forge', description: "What Forge needs from you here, one thing at a time" })
    return next(e)
  })

  on('command.run', { command: 'forge' }, async $ => {
    await update($, view, () => ({ mode: 'list' }) as View)
    await $.ui.open({ id: PANE, title: 'Forge', focus: true, closeOnEscape: true })
    await refresh($)
    return { text: '' }
  })

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const { Box, Text, Select, Button } = $.ui.resolve(e)
    const v = await read($, view)
    const l = await read($, loaded)

    if (v.mode === 'detail') {
      const row = v.row
      return (
        <Box flexDirection="column">
          <Text bold>{row.section}</Text>
          <Text>{v.text}</Text>
          {row.tell && <Text>{`\nNext: tell Claude "${row.tell}"`}</Text>}
          {row.run && <Text>{`\nNext: run ${row.run} in a terminal`}</Text>}
          <Box flexDirection="row" gap={2}>
            {row.tell && (
              <Button hotkey="h" onPress={() => void $.prompt.submit({ text: row.tell ?? '', asUser: true })}>
                hand to Claude
              </Button>
            )}
            <Button hotkey="b" onPress={() => void update($, view, () => ({ mode: 'list' }) as View)}>
              back
            </Button>
          </Box>
        </Box>
      )
    }

    if (l.error) {
      return (
        <Box flexDirection="column">
          <Text>{l.error}</Text>
          <Button hotkey="r" onPress={() => void refresh($)}>refresh</Button>
        </Box>
      )
    }
    if (l.rows.length === 0) {
      return (
        <Box flexDirection="column">
          <Text bold>{l.headline}</Text>
          <Text dimColor>Nothing needs you here.</Text>
          <Button hotkey="r" onPress={() => void refresh($)}>refresh</Button>
        </Box>
      )
    }
    return (
      <Box flexDirection="column">
        <Text bold>{l.headline}</Text>
        <Text dimColor>Pick one to see it and what to do.</Text>
        <Select
          key="rows"
          autoFocus
          options={l.rows.map(r => ({ value: r.key, label: `${r.section} · ${r.label}` }))}
          onSelect={key => {
            const row = l.rows.find(r => r.key === key)
            if (row) void open($, row)
          }}
        />
        <Button hotkey="r" onPress={() => void refresh($)}>refresh</Button>
      </Box>
    )
  })
}
