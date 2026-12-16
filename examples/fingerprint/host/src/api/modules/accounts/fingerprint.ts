import type { PluginManagementTarget } from '../plugins/extensions'
import { t } from '@/i18n'
import { callPluginManagementRoute } from '../plugins/extensions'

export const fingerprintRoute = 'model-fingerprint/v1/sample'

interface Probe {
  accountId: string
  provider: string
  clientKeyId: string
  model: string
}

export interface FingerprintReport {
  bank: string
  decision: 'scored' | 'partial' | 'unscorable' | 'not_model'
  used: number
  candidates: Array<{ name: string, probability: number | null }>
}

export async function detectFingerprint(
  target: PluginManagementTarget,
  probe: Probe,
  signal: AbortSignal,
  progress: (step: number) => void,
): Promise<FingerprintReport> {
  let next: string | undefined
  for (let step = 1; step <= 3; step++) {
    signal.throwIfAborted()
    progress(step)
    const response = await callPluginManagementRoute(target, {
      method: 'POST',
      path: fingerprintRoute,
      contentType: 'application/json',
      body: new TextEncoder().encode(JSON.stringify({ ...probe, next })).buffer,
    }, { signal, silent: true, retry: false })
    const result = JSON.parse(new TextDecoder().decode(response.body))
    if (response.status !== 200)
      throw new Error(fingerprintError(result?.error))
    if (step < 3 && typeof result?.next === 'string' && result.next) {
      next = result.next
      continue
    }
    if (step === 3 && isReport(result?.report))
      return result.report
    break
  }
  throw new Error(t('accounts.fingerprint.errors.internal'))
}

function isReport(report: FingerprintReport | undefined): report is FingerprintReport {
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

function fingerprintError(code: unknown) {
  switch (code) {
    case 'invalid': return t('accounts.fingerprint.errors.invalid')
    case 'access': return t('accounts.fingerprint.errors.access')
    case 'expired': return t('accounts.fingerprint.errors.expired')
    case 'busy': return t('accounts.fingerprint.errors.busy')
    case 'timeout': return t('accounts.fingerprint.errors.timeout')
    case 'upstream': return t('accounts.fingerprint.errors.upstream')
    case 'incomplete': return t('accounts.fingerprint.errors.incomplete')
    default: return t('accounts.fingerprint.errors.internal')
  }
}
