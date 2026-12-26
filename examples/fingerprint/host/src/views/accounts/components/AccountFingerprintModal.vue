<script setup lang="ts">
import type { Account, PluginManagementTarget } from '@/api'
import type { FingerprintReport } from '@/api/modules/accounts/fingerprint'
import { ZButton, ZDialog, ZIconButton, ZSelect } from '@codex-proxy/ui'
import { Fingerprint, RefreshCw } from '@lucide/vue'
import { computed, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { getAccountModels, refreshAccountModels } from '@/api'
import { detectFingerprint } from '@/api/modules/accounts/fingerprint'
import AccountIdentityCell from '@/components/account-identity-cell/index.vue'
import { useApiKeyCatalog } from '@/composables/useApiKeyCatalog'
import { useRequestState } from '@/composables/useRequestState'

const props = defineProps<{ target: PluginManagementTarget }>()
const emit = defineEmits<{ refreshed: [] }>()
const { t, locale } = useI18n({ useScope: 'global' })
const visible = shallowRef(false)
const account = shallowRef<Account>()
const model = shallowRef('')
const key = shallowRef('')
const step = shallowRef(0)
const report = shallowRef<FingerprintReport>()
const models = shallowRef<Array<{ label: string, value: string, description?: string }>>([])
const catalog = useRequestState()
const run = useRequestState()
const { loading: loadingModels, error: modelsError } = catalog
const { loading: running, error: runError } = run
const { keys, loading: loadingKeys, error: keysError, loadKeys, invalidate } = useApiKeyCatalog()
const keyOptions = computed(() => keys.value.filter(item => item.enabled).map(item => ({
  label: item.name || item.prefix,
  value: item.id,
  description: item.prefix,
})))
const canStart = computed(() => !running.value && !loadingModels.value && !loadingKeys.value
  && !!account.value?.enabled && !!model.value && !!key.value)
const warning = computed(() => {
  if (!account.value?.enabled)
    return t('accounts.fingerprint.disabled')
  if (modelsError.value || keysError.value || runError.value)
    return modelsError.value || keysError.value || runError.value
  if (!loadingModels.value && !models.value.length)
    return t('accounts.fingerprint.noModels')
  if (!loadingKeys.value && !keysError.value && !keyOptions.value.length)
    return t('accounts.fingerprint.noKeys')
  return ''
})

function clearResult() {
  report.value = undefined
  run.error.value = ''
  step.value = 0
}
watch([model, key], clearResult, { flush: 'sync' })
watch(visible, (open) => {
  if (open)
    return
  run.invalidate()
  catalog.invalidate()
  invalidate()
}, { flush: 'sync' })

function open(row: Account) {
  account.value = row
  model.value = ''
  key.value = ''
  clearResult()
  visible.value = true
  void loadModels(false)
  void loadKeys().then(() => {
    if (visible.value && account.value === row && keyOptions.value.length === 1)
      key.value = keyOptions.value[0]!.value
  })
}
defineExpose({ open })

async function loadModels(refresh: boolean) {
  const row = account.value
  if (!row || running.value)
    return
  clearResult()
  const id = catalog.start()
  const options = { signal: catalog.signal, silent: true, retry: false }
  const previous = model.value
  model.value = ''
  models.value = []
  try {
    const result = refresh
      ? await refreshAccountModels({ accountId: row.id, provider: row.provider }, options)
      : await getAccountModels({ accountId: row.id }, options)
    if (!catalog.isCurrent(id))
      return
    const { mode, models: list } = row.modelAccess
    const restricted = new Set(list)
    const allowed = new Map<string, string>()
    for (const item of result.models) {
      if (!item.id || (mode === 'allowlist' && !restricted.has(item.id)) || (mode === 'denylist' && restricted.has(item.id)))
        continue
      allowed.set(item.id, item.label || item.id)
    }
    models.value = Array.from(allowed, ([value, label]) => ({
      value,
      label,
      description: value === label
        ? undefined
        : value,
    }))
    if (allowed.has(previous))
      model.value = previous
    else if (models.value.length === 1)
      model.value = models.value[0]!.value
    if (refresh)
      emit('refreshed')
  }
  catch (error) {
    catalog.fail(id, error)
  }
  finally {
    catalog.finish(id)
  }
}

async function start() {
  const row = account.value
  if (!row || !canStart.value)
    return
  clearResult()
  const id = run.start()
  try {
    const result = await detectFingerprint(props.target, {
      accountId: row.id,
      provider: row.provider,
      model: model.value,
      clientKeyId: key.value,
    }, run.signal!, (value) => {
      if (run.isCurrent(id))
        step.value = value
    })
    if (run.isCurrent(id))
      report.value = result
  }
  catch (error) {
    run.fail(id, error)
  }
  finally {
    run.finish(id)
  }
}

const reportTitle = computed(() => {
  switch (report.value?.decision) {
    case 'scored': return t('accounts.fingerprint.scored')
    case 'partial': return t('accounts.fingerprint.partial')
    case 'not_model': return t('accounts.fingerprint.not_model')
    default: return t('accounts.fingerprint.unscorable')
  }
})

function percent(value: number) {
  if (value < 0.001)
    return '<0.1%'
  if (value > 0.999)
    return '>99.9%'
  return value.toLocaleString(locale.value, { style: 'percent', maximumFractionDigits: 1 })
}
</script>

<template>
  <ZDialog
    v-model="visible"
    :title="t('accounts.fingerprint.title')"
    :description="t('accounts.fingerprint.description')"
    width="36rem"
  >
    <div v-if="account" class="flex min-w-0 flex-col gap-4">
      <div class="rounded-z-card bg-z-fill-quaternary px-4 py-3">
        <AccountIdentityCell :account="account" size="lg" show-plan show-notes />
      </div>
      <div class="grid gap-x-4 gap-y-2 sm:grid-cols-2">
        <div class="grid min-w-0 gap-1">
          <div class="flex min-h-8 items-center justify-between">
            <span class="text-z-sm font-emphasis text-z-text">{{ t('accounts.connectionTest.model') }}</span>
            <ZIconButton
              size="small"
              :aria-label="t('accounts.connectionTest.refreshModels')"
              :loading="loadingModels"
              :disabled="running || loadingModels"
              @click="loadModels(true)"
            >
              <RefreshCw class="size-3.5" />
            </ZIconButton>
          </div>
          <ZSelect
            v-model="model"
            filterable
            :aria-label="t('accounts.connectionTest.model')"
            :options="models"
            :disabled="running || loadingModels"
            :placeholder="loadingModels ? t('accounts.connectionTest.loadingModels') : t('accounts.connectionTest.modelPlaceholder')"
            :no-data-text="t('accounts.fingerprint.noModels')"
          />
        </div>
        <div class="grid min-w-0 gap-1">
          <span class="flex min-h-8 items-center text-z-sm font-emphasis text-z-text">{{ t('accounts.fingerprint.key') }}</span>
          <ZSelect
            v-model="key"
            filterable
            :aria-label="t('accounts.fingerprint.key')"
            :options="keyOptions"
            :disabled="running || loadingKeys"
            :placeholder="t('accounts.fingerprint.chooseKey')"
            :no-data-text="t('accounts.fingerprint.noKeys')"
          />
        </div>
      </div>
      <p v-if="warning" role="alert" class="m-0 text-z-sm text-z-error-text">
        {{ warning }}
      </p>
      <div v-if="running" class="grid gap-2 text-z-sm text-z-text-secondary" role="status">
        {{ t('accounts.fingerprint.progress', { step }) }}
        <div aria-hidden="true" class="flex gap-1.5">
          <span
            v-for="index in 3"
            :key="index"
            class="h-1 flex-1 rounded-full"
            :class="index < step ? 'bg-z-primary' : index === step ? 'bg-z-primary motion-safe:animate-pulse' : 'bg-z-fill-secondary'"
          />
        </div>
      </div>
      <section v-else-if="report" aria-live="polite" class="grid gap-3 rounded-z-card bg-z-fill-quaternary p-4">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="inline-flex items-center gap-2 font-heavy text-z-text">
            <Fingerprint class="size-4 text-z-link" />
            {{ reportTitle }}
          </span>
          <span class="text-z-xs text-z-text-secondary">{{ t('accounts.fingerprint.valid', { count: report.used }) }}</span>
        </div>
        <div v-for="(item, index) in report.candidates" :key="item.name" class="flex min-w-0 items-center gap-3 text-z-sm">
          <span class="text-z-text-quaternary">{{ index + 1 }}</span>
          <span class="min-w-0 flex-1 font-mono break-all" :class="index === 0 ? 'font-heavy text-z-link' : 'text-z-text'">{{ item.name }}</span>
          <span v-if="item.probability !== null && report.decision === 'scored'" class="text-z-text tabular-nums">
            {{ percent(item.probability) }}
          </span>
        </div>
        <p class="m-0 text-z-xs leading-relaxed text-z-text-secondary">
          {{ t('accounts.fingerprint.scope', { date: report.bank.slice(0, 10) }) }}
        </p>
      </section>
    </div>
    <template #footer>
      <ZButton @click="visible = false">
        {{ running ? t('accounts.fingerprint.stop') : t('common.actions.close') }}
      </ZButton>
      <ZButton type="primary" :disabled="!canStart" :loading="running" @click="start">
        {{ report || runError ? t('accounts.fingerprint.retry') : t('accounts.fingerprint.start') }}
      </ZButton>
    </template>
  </ZDialog>
</template>
