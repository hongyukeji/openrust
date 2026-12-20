// 隔离站点由另一进程创建入队后撤权的博客审核批次。
import {client,header} from './session.mts'
declare const process: {argv: string[]}
const [id,cancelled]=process.argv.slice(2)
const batches='/dashboard/batches'
const failures='/dashboard/failures'
const list=(await client.GET(batches)).data?.data
const batch=list?.items.find(item=>item.id===id)
if (!batch || batch.failed!==1 || batch.retryable!==1 || batch.finished_at!==null || batch.progress!==0) throw Error('批次进度错误')
const older=(await client.GET(batches,{params:{query:{before:id}}})).data?.data
if (!older || older.items.some(item=>item.id===id)) throw Error('批次游标重复')
const failure=(await client.GET(failures,{params:{query:{page:1}}})).data?.data.items.find(item=>item.batch===id)
if (!failure || failure.job!=='admin.bulk.blog-reviews' || 'payload' in failure || !failure.failed_at) throw Error('失败记录投影错误')
const duplicate=await client.POST('/dashboard/failures/retry',{params:{header},body:{ids:[failure.id,failure.id]}})
if (duplicate.response.status!==422) throw Error('重复编号未拒绝')
const remove=await client.POST('/dashboard/failures/delete',{params:{header},body:{ids:['not-found']}})
if (remove.data?.data.items[0]?.status!=='missing') throw Error('不存在的失败项')
const cancel='/dashboard/batches/{batch}/cancel'
const params={header,path:{batch:cancelled}}
for(const expected of [204,409]){
    const response=await client.POST(cancel,{params})
    if(response.response.status!==expected)throw Error('取消批次期望 '+expected+' 实际 '+response.response.status+' '+JSON.stringify(response.error))
}
const retry=await client.POST('/dashboard/batches/{batch}/retry',{params:{header,path:{batch:id}}})
const result=retry.data?.data.items[0]
if (result?.status!=='queued' || result.id!==failure.id) throw Error('重试未入队')
console.log('Batch cursor, failure list, validation, cancel and retry PASS')

const start=await client.POST('/blog-articles/import/queue',{
    params:{header},body:{file:'articles.csv'},bodySerializer({file}){
        const form=new FormData()
        form.set('file',new Blob(['title,content\r\nCancel me,Body\r\n'],{type:'text/csv'}),file)
        return form
    }
})
const receipt=start.data?.data
if (!receipt?.batch || receipt.attempt!==1) throw Error('导入未入队')
const history=await client.GET('/blog-articles/transfers')
const current=history.data?.data[0]
if (!current || current.id!==receipt.id || current.status!=='queued') throw Error('导入记录缺失')
const command={params:{header,path:{record:receipt.id}},body:{attempt:receipt.attempt}}
const stopped=await client.POST('/blog-articles/transfers/{record}/cancel',command)
if (stopped.response.status!==204) throw Error('导入取消失败')
const repeat=await client.POST('/blog-articles/transfers/{record}/retry',command)
if (repeat.response.status!==409) throw Error('不应重试已取消的导入')
console.log('Typed import, history, cancellation and retry conflict PASS')
