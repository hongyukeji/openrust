import assert from 'node:assert/strict'
import {createInterface} from 'node:readline'
const input=createInterface({input:process.stdin})[Symbol.asyncIterator]()
export async function invoke(method, ...parameters) {
    process.stdout.write(JSON.stringify([method, ...parameters])+'\n')
    const reply=await input.next()
    assert.ok(!reply.done, '验收宿主已退出')
    return JSON.parse(reply.value)
}
