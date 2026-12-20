// 只核对生成模块的自定义显示、规格映射和带参数动作。通用往返由文章与主题验证。
import {client,header} from './session.mts'

const created=await client.POST('/products',{params:{header},body:{
    title:'Book',stock:5,variants:[{sku:'A',price:120}],
}})
const record=created.data?.data.id
if(!record)throw Error('商品创建失败')
const path={record},params={path,header}
const versions=(v:number)=>({versions:{[record]:v}})
const read=async()=> (await client.GET('/products/{record}',{params:{path}})).data?.data
const first=await read()
const id=first?.variants?.[0]?.id
if(!first||!id||first.stock!==5||first.$display?.stock!=='库存 5')throw Error('商品规格或库存显示不正确')
const edit=await client.PATCH('/products/{record}',{params,body:{
    ...versions(1),title:'Book 2',variants:[{id,sku:'B',price:100}],
}})
if(!edit.response.ok)throw Error('编辑商品失败')
const adjust=(v:number,quantity:number)=>client.POST('/products/{record}/actions/restock',{params,body:{
    ...versions(v),quantity,
}})
if((await adjust(1,9)).response.status!==409||(await adjust(2,-1)).response.status!==422)
    throw Error('版本或参数未校验')
if(!(await adjust(2,9)).response.ok)throw Error('盘点失败')
const result=await read()
if(result?.stock!==9||result.variants?.[0]?.id!==id||result.variants[0].sku!=='B'||result.variants[0].price!==100||result.revision!==3)throw Error('库存或规格不一致')

if(!(await client.DELETE('/products/{record}',{params,body:versions(3)})).response.ok||
    !(await client.DELETE('/products/{record}/force',{params,body:versions(4)})).response.ok)
    throw Error('未清理扩展夹具')
console.log('Generated module display, nested mapping and custom action PASS')
