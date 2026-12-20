// 商品使用独立的目录、版本列和库存动作。客户端只依赖生成的类型。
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
if(result?.stock!==9||result.variants?.[0]?.sku!=='B'||result.revision!==3)throw Error('库存或规格不一致')
const remove=(v:number)=>client.DELETE('/products/{record}',{params,body:versions(v)})
if(!(await remove(3)).response.ok||await read())throw Error('软删除失败')
const trash=await client.GET('/products/trash',{})
if(trash.data?.data[0]?.id!==record)throw Error('回收站缺少商品')
if(!(await client.POST('/products/{record}/restore',{params,body:versions(4)})).response.ok
    ||(await read())?.variants?.[0]?.id!==id)throw Error('恢复后规格不一致')
if(!(await remove(5)).response.ok||!(await client.DELETE('/products/{record}/force',{params,body:versions(6)})).response.ok)
    throw Error('永久删除失败')
declare const process:{argv:string[]}
const peer=Number(process.argv[2])
const target={record:peer}
const before=(await client.GET('/products/{record}',{params:{path:target}})).data?.data
const variant=before?.variants?.[0]
if(!before||before.title!=='Shop browser'||before.stock!==17||!variant?.id||variant.sku!=='Box')
    throw Error('没有读到页面创建的商品和规格')
const options={path:target,header}
const changed=await client.PATCH('/products/{record}',{params:options,body:{
    versions:{[peer]:1},title:'Shop client',variants:[{id:variant.id,sku:'Bundle',price:25}],
}})
if(!changed.response.ok)throw Error('独立客户端修改商品失败')
const counted=await client.POST('/products/{record}/actions/restock',{
    params:options,body:{versions:{[peer]:2},quantity:23},
})
if(!counted.response.ok||(await client.GET('/products/{record}',{params:{path:target}})).data?.data.variants?.[0]?.id!==variant.id)
    throw Error('规格编号被更换或库存盘点失败')
console.log('Shop TypeScript CRUD, nested variant, stock action and restore PASS')
