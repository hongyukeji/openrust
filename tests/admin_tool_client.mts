// 独立工具不调用前端页面或 Schema。
import {client,header} from './session.mts'

const path='/pages/estimate/submit'
const params={header}
const invalid=await client.POST(path,{params,body:{units:100}})
if(invalid.response.status!==422)throw Error('未校验数量与说明的联动条件')
const valid=await client.POST(path,{params,body:{units:100,note:'Estimate'}})
const result=valid.data?.data[0]
if(result?.type!=='statistic'||result.value!=='500')throw Error('预计用量错误')
console.log('Independent page tool client PASS')
