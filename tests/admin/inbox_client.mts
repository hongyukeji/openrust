// 由另一进程写入两位收件人的消息。当前会话只能操作本人的记录。
import {client,header} from './session.mts'

const inbox='/notifications'
const mark='/notifications/{notification}/read'
const query={unread:1,type:'client.fixture',created_from:'2026-12-01',created_through:'2026-12-31'} as const
const unread=async()=> (await client.GET(inbox,{params:{query}})).data
const first=await unread()
const notice=first?.data[0]
if (!notice?.unread || first?.meta.total!==1 || notice.resource!==null ||
    notice.sender!==null || notice.title!=='Inbox' || !notice.created_at) throw Error('消息范围或投影错误')
const params={header,path:{notification:notice.id}}
const other={header,path:{notification:'00000000-0000-4000-8000-000000000002'}}
function expectStatus(actual:number|undefined,expected:number,action:string){
    if(actual!==expected)throw Error(action+' 实际结果 '+actual+'，期望 '+expected)
}
expectStatus((await client.PUT(mark,{params:other})).response.status,404,'他人消息')
expectStatus((await client.PUT(mark,{params})).response.status,204,'已读')
expectStatus((await unread())?.meta.total,0,'标记后未读数')
expectStatus((await client.DELETE(mark,{params})).response.status,204,'未读')
expectStatus((await unread())?.meta.total,1,'恢复后未读数')
expectStatus((await client.PUT('/notifications/read',{params:{header},body:{}})).response.status,204,'全部已读')
expectStatus((await unread())?.meta.total,0,'全部已读后的未读数')

const event='admin.api.login'
const mine=(await client.GET('/me/activity',{params:{query:{event,created_from:0}}})).data?.data
const entry=mine?.items[0]
if (!entry || entry.event!==event || entry.actor!=='1' || typeof entry.created_at!=='number' ||
    'ids' in entry || 'role' in entry) throw Error('个人记录字段不符')
const logs=(await client.GET('/audit',{params:{query:{actor:1,event}}})).data?.data
if (!logs?.items.some(row=>row.id===entry.id && row.actor===entry.actor)) throw Error('按账号查不到对应记录')
const older=(await client.GET('/me/activity',{params:{query:{before:entry.id,event}}})).data?.data
if (!older || older.items.some(row=>row.id>=entry.id)) throw Error('游标未排除上一条记录')
if ((await client.GET('/audit',{params:{query:{created_from:10,created_before:10}}})).response.status!==422)
    throw Error('空时间区间应当拒绝')
console.log('Recipient isolation, notification read status, personal history and audit cursor PASS')
