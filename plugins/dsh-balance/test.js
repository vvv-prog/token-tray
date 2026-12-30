// node --test plugins/dsh-balance/test.js
import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { apply } from './index.js'

test('Host forwards only numeric wallets, once per request', async () => {
  const root = await mkdtemp(join(tmpdir(), 'tray-dsh-'))
  const dir = join(root, 'token-tray')
  await mkdir(dir)
  process.env.LOCALAPPDATA = root
  let cleanup, calls = 0, result
  apply({
    effect: setup => { cleanup = setup() },
    deepseekAccount: {
      getBalance: async () => { calls++; return result }
    }
  })
  try {
    for (const [i, [mock, status]] of [
      [{status:'ready', private:'redact', value:[{currency:'CNY',balance:'4.00',key:'redact'}], bonusWallets:[]}, 'ready'],
      [null, 'signed-out'],
      [{status:'ready', value:[{currency:'CNY',balance:'redact'}], bonusWallets:[]}, 'failed']
    ].entries()) {
      result = mock
      const nonce = String(i).repeat(32)
      await writeFile(join(dir,'dsh.request'), nonce)
      await wait(1700)
      const reply = await readFile(join(dir,nonce+'.reply'),'utf8')
      assert.equal(JSON.parse(reply).status,status)
      assert.equal(reply.includes('redact'),false)
      assert.equal(calls,i+1)
    }
  } finally {
    cleanup()
    await rm(root,{recursive:true,force:true})
  }
})
