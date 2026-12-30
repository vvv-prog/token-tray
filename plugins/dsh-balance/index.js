// Opt-in Windows Host bundle. Never request identity, headers or credentials.
import { readFile, stat, writeFile, rename, unlink } from 'node:fs/promises'
import { join, isAbsolute } from 'node:path'

export const inject = ['deepseekAccount']

function wallets(rows) {
  if (!Array.isArray(rows) || rows.length > 2) throw Error()
  return rows.map(({currency, balance}) => {
    if (!['CNY', 'USD'].includes(currency) || typeof balance !== 'string' ||
        balance.length > 24 || !/^-?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(balance) ||
        Math.abs(Number(balance.split(/e/i)[1] ?? 0)) > 100) throw Error()
    return {currency, total_balance: balance}
  })
}

export function apply(ctx) {
  const root = process.env.LOCALAPPDATA
  if (!root || !isAbsolute(root)) return
  const request = join(root, 'token-tray', 'dsh.request')
  ctx.effect(() => {
    let active = true, busy = false, last = ''
    const timer = setInterval(async () => {
      if (busy) return
      busy = true
      try {
        const info = await stat(request)
        if (!info.isFile() || info.size !== 32 || Date.now() - info.mtimeMs > 8000) return
        const nonce = await readFile(request, 'utf8')
        if (!/^[a-f0-9]{32}$/.test(nonce) || last === nonce) return
        last = nonce
        let reply = {status: 'failed'}
        try {
          const result = await ctx.deepseekAccount.getBalance({
            version: process.env.DSH_CLIENT_VERSION || '0.2.10',
            locale: Intl.DateTimeFormat().resolvedOptions().locale,
            timezoneOffsetSeconds: -60 * new Date().getTimezoneOffset()
          })
          if (result === null) reply = {status: 'signed-out'}
          else if (result.status === 'ready') reply = {
            status: 'ready', value: wallets(result.value), bonusWallets: wallets(result.bonusWallets)
          }
        } catch { /* Never forward Host errors */ }
        if (!active || await readFile(request, 'utf8') !== nonce) return
        const file = join(root, 'token-tray', nonce + '.reply')
        await writeFile(file + '.tmp', JSON.stringify(reply), {flag: 'wx'})
        try { await rename(file + '.tmp', file) }
        finally { await unlink(file + '.tmp').catch(() => {}) }
        setTimeout(() => unlink(file).catch(() => {}), 10000).unref()
      } catch { /* No active request */ }
      finally { busy = false }
    }, 750)
    timer.unref?.()
    return () => { active = false; clearInterval(timer) }
  })
}
