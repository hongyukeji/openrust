import {client, header} from './session.mts'

async function pending() {
    const rows = await client.GET('/blog-reviews', {params:{query:{search:'Contract'}}})
    const records = rows.data?.data
    if (records?.length !== 2 || !records.every(row=>row.review_state==='pending' && row.review_version===1))
        throw Error('未保持两条待审记录')
    return records.map(row=>row.id).sort((a,b)=>a-b)
}
const ids = await pending()
const versions = Object.fromEntries(ids.map(id=>[id,1]))
const reject = (reason:string, snapshot=versions) => client.POST('/blog-reviews/bulk/reject', {
    params:{header}, body:{ids, versions:snapshot, reason},
})
const invalid = await reject('   ')
if (invalid.response.status !== 422 || !invalid.error?.errors?.reason?.length) throw Error('缺少退回原因校验')
const stale = await reject('Revise', {...versions,[ids[1]]:2})
if (stale.response.status !== 409 || stale.error?.code !== 'conflict') throw Error('批量审核未拒绝过期项')
await pending()
const applied = await reject('Revise')
if (applied.data?.data.ids.join(',') !== ids.join(',')) throw Error('退回结果与选择不一致')
if ((await reject('Revise')).response.status !== 409) throw Error('重复审核未被拒绝')
console.log('Typed rejection, invalid reason, stale batch rollback and replay PASS')
