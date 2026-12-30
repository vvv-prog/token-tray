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
    const request = join(dir,'dsh.request')
    await writeFile(request,'f'.repeat(32))
    const {utimes}=await import('node:fs/promises')
    await utimes(request,1,1)
    await wait(1000)
    assert.equal(calls,0)
    for (const [i, [mock, status]] of [
      [{status:'ready', private:'redact', value:[{currency:'CNY',balance:'4.00',key:'redact'}], bonusWallets:[]}, 'ready'],
      ...['0E-16','.5','10.','-0.00','1e+3','1e999','NaN'].map((balance,i) =>
        [{status:'ready',value:[{currency:'USD',balance}],bonusWallets:[]}, i<5?'ready':'failed']),
      [null, 'signed-out'],
      [{status:'ready', value:[{currency:'CNY',balance:'redact'}], bonusWallets:[]}, 'failed']
    ].entries()) {
      result = mock
      const nonce = String(i).repeat(32)
      await writeFile(join(dir,'dsh.request'), nonce)
      await wait(i===0?1800:1150)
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
