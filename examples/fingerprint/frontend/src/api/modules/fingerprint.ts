import { request } from '../request'

export interface Account {
  id: string
  name: string
  email: string | null
  provider: string
  enabled: boolean
  modelAccess: { mode: 'all' | 'allowlist' | 'denylist', models: string[] }
}

export interface Key { id: string, name: string }
export interface Option { value: string, label: string, description?: string, disabled?: boolean }
interface Probe { accountId: string, provider: string, model: string, clientKeyId: string }

export interface Report {
  bank: string
  decision: 'scored' | 'partial' | 'unscorable' | 'not_model'
  used: number
  candidates: Array<{ name: string, probability: number | null }>
}

export async function accounts() {
  const rows = new Map<string, Account>()
  for (let page = 1; ; page++) {
    const { items, more } = await request<{ items: Account[], more: boolean }>('accounts', { page })
    const count = rows.size
    for (const row of items)
      rows.set(row.id, row)
    if (!more) {
      return [
        ...rows.values(),
      ]
    }
    if (rows.size === count)
      throw new Error('账号分页已变化，请刷新列表')
  }
}

export async function keys() {
  const rows = new Map<string, Key>()
  const seen = new Set<string>()
  let cursor: string | null = null
  do {
    const result: { items: Key[], cursor: string | null } = await request('keys', { cursor })
    for (const key of result.items)
      rows.set(key.id, key)
    cursor = result.cursor
    if (cursor && seen.has(cursor))
      throw new Error('密钥分页已变化，请刷新列表')
    if (cursor)
      seen.add(cursor)
  } while (cursor)
  return [
    ...rows.values(),
  ]
}

export async function models(account: Account, refresh: boolean) {
  const result = await request<{ models: { id: string, label: string }[] }>('models', { accountId: account.id, refresh })
  const { mode, models } = account.modelAccess
  const ids = new Set(models)
  const options = new Map<string, Option>()
  for (const { id, label } of result.models) {
    if (!id || (mode === 'allowlist' && !ids.has(id)) || (mode === 'denylist' && ids.has(id)))
      continue
    options.set(id, {
      value: id,
      label: label || id,
      description: label && label !== id
        ? id
        : undefined,
    })
  }
  return [
    ...options.values(),
  ]
}

export async function detect(probe: Probe, signal: AbortSignal, progress: (step: number) => void) {
  let next: string | undefined
  for (let step = 1; step <= 3; step++) {
    signal.throwIfAborted()
    progress(step)
    const result: { next?: string, report?: Report } = await request('sample', { ...probe, next })
    signal.throwIfAborted()
    if (step < 3 && typeof result.next === 'string' && result.next) {
      next = result.next
      continue
    }
    if (step === 3 && isReport(result.report))
      return result.report
    break
  }
  throw new Error('检测结果不完整，请检查插件版本')
}

function isReport(report: Report | undefined): report is Report {
  if (!report || typeof report.bank !== 'string' || !Number.isInteger(report.used) || report.used < 0 || report.used > 3)
    return false
  if (!Array.isArray(report.candidates) || report.candidates.length > 3)
    return false
  if (report.decision === 'not_model' || report.decision === 'unscorable')
    return report.candidates.length === 0
  if (report.decision !== 'partial' && report.decision !== 'scored')
    return false
  if (report.decision === 'scored' && report.used !== 3)
    return false
  return report.candidates.length > 0 && report.candidates.every(item => typeof item?.name === 'string'
    && (item.probability === null || (Number.isFinite(item.probability) && item.probability >= 0 && item.probability <= 1)))
}
