<script setup lang="ts">
import type { Account, Key, Option, Report } from './api/modules/fingerprint'
import { ZButton, ZConfigProvider, ZIconButton, ZSelect } from '@codex-proxy/ui'
import { zhHans } from '@codex-proxy/ui/locale'
import { ChartNoAxesColumn, Fingerprint, RefreshCw, ScanLine } from '@lucide/vue'
import { computed, onMounted, onUnmounted, shallowRef, watch } from 'vue'
import * as api from './api/modules/fingerprint'

const accounts = shallowRef<Account[]>([])
const keys = shallowRef<Key[]>([])
const models = shallowRef<Option[]>([])
const accountId = shallowRef('')
const clientKeyId = shallowRef('')
const model = shallowRef('')
const loading = shallowRef(true)
const fetching = shallowRef(false)
const error = shallowRef('')
const catalogError = shallowRef('')
const report = shallowRef<Report>()
const step = shallowRef(0)
let generation = 0
let run: AbortController | undefined
const current = computed(() => accounts.value.find(row => row.id === accountId.value))
const accountOptions = computed(() => accounts.value.map(row => ({
  value: row.id,
  label: [row.name, row.email].filter((s, i, all) => s && all.indexOf(s) === i).join(' · ') || row.id,
  description: `${row.provider} · ${row.id.slice(-8)}${row.enabled ? '' : ' · 已停用'}`,
  disabled: !row.enabled,
})))
const keyOptions = computed(() => keys.value.map(key => ({
  label: key.name || key.id,
  value: key.id,
  description: key.id.slice(-8),
})))
const ready = computed(() => !loading.value && !fetching.value && current.value?.enabled
  && models.value.some(m => m.value === model.value) && keys.value.some(k => k.id === clientKeyId.value))
const help = computed(() => {
  if (loading.value)
    return ''
  if (catalogError.value)
    return catalogError.value
  if (!accounts.value.some(a => a.enabled))
    return '请先在账号管理中添加或启用账号'
  if (!keys.value.length)
    return '请先启用一个有权访问目标账号的 Client Key'
  if (current.value && !fetching.value && !models.value.length)
    return '没有可选模型，请刷新上游模型或检查账号的模型限制'
  return ''
})

function clear() {
  report.value = undefined
  error.value = ''
}

async function load() {
  if (step.value)
    return
  ++generation
  loading.value = true
  clientKeyId.value = ''
  fetching.value = false
  clear()
  catalogError.value = ''
  const previous = accountId.value
  accountId.value = ''
  accounts.value = []
  keys.value = []
  try {
    const [list, enabled] = await Promise.all([
      api.accounts(),
      api.keys(),
    ])
    accounts.value = list
    keys.value = enabled
    clientKeyId.value = enabled.length === 1
      ? enabled[0]!.id
      : ''
    const available = list.filter(row => row.enabled)
    accountId.value = available.find(row => row.id === previous)?.id ?? (available.length === 1
      ? available[0]!.id
      : '')
  }
  catch (cause) {
    catalogError.value = (cause as Error).message
  }
  finally {
    loading.value = false
  }
}

async function loadModels(refresh: boolean) {
  const row = current.value
  const ticket = ++generation
  const previous = refresh ? model.value : ''
  model.value = ''
  models.value = []
  clear()
  catalogError.value = ''
  fetching.value = !!row
  if (!row)
    return
  try {
    const result = await api.models(row, refresh)
    if (ticket !== generation)
      return
    models.value = result
    model.value = result.find(m => m.value === previous)?.value ?? (result.length === 1
      ? result[0]!.value
      : '')
  }
  catch (cause) {
    if (ticket === generation)
      catalogError.value = (cause as Error).message
  }
  finally {
    if (ticket === generation)
      fetching.value = false
  }
}

watch(accountId, () => loadModels(false), { flush: 'sync' })
watch([model, clientKeyId], clear, { flush: 'sync' })
onMounted(load)
onUnmounted(() => {
  ++generation
  run?.abort()
})

async function start() {
  const row = current.value
  if (!row || !ready.value || step.value)
    return
  clear()
  const controller = new AbortController()
  run = controller
  try {
    const result = await api.detect({
      accountId: row.id,
      provider: row.provider,
      clientKeyId: clientKeyId.value,
      model: model.value,
    }, controller.signal, (value) => { step.value = value })
    if (!controller.signal.aborted)
      report.value = result
  }
  catch (cause) {
    if (!controller.signal.aborted)
      error.value = (cause as Error).message
  }
  finally {
    if (run === controller) {
      run = undefined
      step.value = 0
    }
  }
}

function cancel() {
  run?.abort()
  run = undefined
  step.value = 0
  error.value = '已停止后续采样，已发出的请求仍可能计费'
}

const titles = {
  scored: '最接近的模型',
  partial: '样本不足，仅供参考',
  unscorable: '有效样本不足，无法比对',
  not_model: '回复不符合采样要求',
}
function percent(n: number) {
  return n < 0.001
    ? '<0.1%'
    : n > 0.999
      ? '>99.9%'
      : n.toLocaleString('zh-CN', { style: 'percent', maximumFractionDigits: 1 })
}
</script>

<template>
  <ZConfigProvider :locale="zhHans">
    <main class="grid min-w-0 items-start gap-4 font-sans text-z-sm text-z-text lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
      <section class="panel">
        <div class="flex items-center justify-between gap-2">
          <h2><ScanLine />检测设置</h2>
          <ZButton size="small" text :disabled="!!step || loading" @click="load">
            <RefreshCw class="mr-1 size-3.5" :class="{ 'animate-spin': loading }" />刷新列表
          </ZButton>
        </div>
        <div class="field">
          <span>账号</span>
          <ZSelect v-model="accountId" aria-label="账号" filterable :options="accountOptions" :disabled="!!step || loading" :placeholder="loading ? '正在加载账号' : '搜索账号名称或邮箱'" />
          <span v-if="current" class="text-z-xs wrap-anywhere text-z-text-secondary">{{ current.provider }} · {{ current.id.slice(-8) }}</span>
        </div>
        <div class="field">
          <div class="flex items-center justify-between">
            <span>测试模型</span>
            <ZIconButton text size="small" aria-label="刷新上游模型" :disabled="!!step || !current || fetching" @click="loadModels(true)">
              <RefreshCw class="size-4" :class="{ 'animate-spin': fetching }" />
            </ZIconButton>
          </div>
          <ZSelect v-model="model" aria-label="测试模型" filterable :disabled="!!step || !current || fetching" :options="models" :placeholder="fetching ? '正在获取模型' : current ? '选择上游模型' : '请先选择账号'" />
        </div>
        <div class="field">
          <span>计费密钥</span>
          <ZSelect v-model="clientKeyId" aria-label="计费密钥" filterable :options="keyOptions" :disabled="!!step || loading" placeholder="选择 Client Key" />
        </div>
        <p v-if="help || error" role="alert" class="m-0 text-z-error-text">
          {{ help || error }}
        </p>
        <p class="m-0 text-z-xs leading-relaxed text-z-text-secondary">
          每轮向所选账号发送 3 次模型请求，消耗所选密钥的额度。指纹在本机比对
        </p>
        <ZButton v-if="step" @click="cancel">
          停止后续采样
        </ZButton>
        <ZButton v-else type="primary" :disabled="!ready" @click="start">
          <Fingerprint class="mr-1.5 size-4" />{{ report || error ? '重新检测' : '开始检测' }}
        </ZButton>
      </section>
      <section class="panel" aria-live="polite">
        <h2><ChartNoAxesColumn />检测结果</h2>
        <div v-if="step" role="status" class="grid gap-3 py-8 text-center">
          <span>正在采样 {{ step }} / 3</span>
          <div class="flex gap-1.5" aria-hidden="true">
            <span v-for="n in 3" :key="n" class="h-1.5 flex-1 rounded-full" :class="n <= step ? 'bg-z-primary' : 'bg-z-fill-secondary'" />
          </div>
        </div>
        <template v-else-if="report">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="font-emphasis">{{ titles[report.decision] }}</span>
            <span class="text-z-xs text-z-text-secondary">有效样本 {{ report.used }} / 3</span>
          </div>
          <div v-for="(candidate, index) in report.candidates" :key="index" class="grid gap-2">
            <div class="flex items-center gap-3">
              <span class="text-z-text-tertiary">{{ index + 1 }}</span>
              <span class="min-w-0 flex-1 font-mono wrap-anywhere" :class="{ 'font-heavy text-z-link': !index }">{{ candidate.name }}</span>
              <span v-if="candidate.probability !== null" class="tabular-nums">{{ percent(candidate.probability) }}</span>
            </div>
            <div v-if="candidate.probability !== null" class="h-1.5 overflow-hidden rounded-full bg-z-fill-secondary">
              <div class="h-full rounded-full bg-z-primary" :class="{ 'opacity-50': index }" :style="{ width: `${candidate.probability * 100}%` }" />
            </div>
          </div>
          <p class="m-0 text-z-xs leading-relaxed text-z-text-secondary">
            参考库 {{ report.bank.slice(0, 10) }} · 概率仅表示库内模型的相对匹配程度，不能证明真实模型身份
          </p>
        </template>
        <div v-else class="grid justify-items-center gap-3 py-8 text-center text-z-text-secondary lg:py-20">
          <Fingerprint class="size-10 text-z-text-quaternary" />
          <span>完成检测后，这里会显示最接近的候选模型</span>
        </div>
      </section>
    </main>
  </ZConfigProvider>
</template>
