// @env browser
interface Bridge {
  readonly version: number
  request: (input: { method: 'POST', path: string, contentType: string, body: string }) => Promise<{
    status: number
    contentType: string
    body: ArrayBuffer
  }>
}

declare global {
  interface Window {
    readonly codexProxyPlugin?: Bridge
  }
}

const errors: Record<string, string> = {
  invalid: '检测参数无效，请刷新列表后重新选择',
  access: '所选密钥无权使用此账号或模型',
  expired: '检测已过期或目标已改变，请重新检测',
  busy: '服务繁忙或并发已满，请稍后再试',
  upstream: '模型请求失败，请检查账号状态、模型权限和密钥额度',
  timeout: '采样超时或已取消',
  incomplete: '未收到完整的文本回复，本次检测已停止',
  internal: '指纹比对失败，请检查插件版本',
}

export async function request<T>(route: 'accounts' | 'keys' | 'models' | 'sample', data: object): Promise<T> {
  const host = window.codexProxyPlugin
  if (!host || host.version !== 2)
    throw new Error('请从 CPR 的插件菜单打开模型指纹检测')
  const fallback = route === 'sample'
    ? '采样中断，已发送的请求可能计费'
    : '目录加载失败，请检查账号状态和插件版本'
  const reply = await host.request({
    method: 'POST',
    path: `model-fingerprint/v1/${route}`,
    contentType: 'application/json',
    body: JSON.stringify(data),
  }).catch(() => { throw new Error(fallback) })
  if (reply.contentType.split(';')[0]?.trim() !== 'application/json')
    throw new Error(fallback)
  let value
  try {
    value = JSON.parse(new TextDecoder().decode(reply.body))
  }
  catch {
    throw new Error(fallback)
  }
  if (reply.status !== 200) {
    throw new Error(route === 'sample'
      ? errors[value?.error] ?? fallback
      : fallback)
  }
  return value as T
}
