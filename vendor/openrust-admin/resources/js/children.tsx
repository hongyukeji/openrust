import { useState } from 'react'
import { closestCenter, DndContext, KeyboardSensor, PointerSensor, useSensor, useSensors } from '@dnd-kit/core'
import { restrictToVerticalAxis } from '@dnd-kit/modifiers'
import { SortableContext, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from '@dnd-kit/sortable'
import { CSS } from '@dnd-kit/utilities'
import { HolderOutlined, ArrowDownOutlined, ArrowUpOutlined, DeleteOutlined, PlusOutlined } from '@ant-design/icons'
import { Button, Card, ConfigProvider, Pagination, Form, Input, InputNumber, Space, Switch, Typography } from 'antd'
import { controlInput, fieldDefaults, fieldValue, optionLabel, inputType, requiredRule, type ValueField, type ListValue } from './field-value'
import { language, editorText, moduleText, rowText } from './languages'

export type Conditions = [string,string][]
export function isRequired(conditions: Conditions | undefined, values?: Record<string,unknown>) {
    return conditions?.some(([key, expected]) => {
        const value = values?.[key]
        return value === null ? expected.toLowerCase()==='null' : value !== undefined && String(value) === expected
    }) ?? false
}

type Column = ValueField & {
    name: string
    label: string
    initial?: string
    required: boolean
    required_if?: Conditions
    only_when_required?:boolean
    options?: [string,string][]
}
export type ChildTable = { name: string; label: string; fields: Column[]; writable: boolean; max: number }

function Cell({ table, index, column }: { table: string; index: number; column: Column }) {
    const form = Form.useFormInstance()
    const linked = Form.useWatch(values => isRequired(column.required_if, values[table]?.[index]), form)
    const required = column.required || linked
    return <Form.Item hidden={column.only_when_required&&!linked} label={column.label} name={[index,column.name]} required={required}
        rules={required ? [requiredRule(column)] : []}
        valuePropName={column.kind==='boolean'?'checked':'value'}>
        {controlInput(column,[table,index]) ?? (
            column.kind==='boolean' ? <Switch/> : column.kind==='integer' ? <InputNumber precision={0}/> :
            column.kind==='textarea' ? <Input.TextArea autoSize={{minRows:2,maxRows:6}}/> : <Input type={inputType(column)}/>)}
    </Form.Item>
}

// 保留未保存的输入供用户切回，生成提交载荷时才清空不适用的列。
export function childPayload(table:ChildTable, rows:Record<string,unknown>[]) {
    return rows.map(row=>{
        const result={...row}
        for(const field of table.fields) {
            if(field.only_when_required&&!isRequired(field.required_if,row))result[field.name]=null
        }
        return result
    })
}

export function SortableRows({rows,busy,move,children}:{
    rows:{key:number}[];busy:boolean;move:(from:number,to:number)=>void;children:React.ReactNode
}) {
    const sensors=useSensors(
        useSensor(PointerSensor,{activationConstraint:{distance:6}}),
        useSensor(KeyboardSensor,{coordinateGetter:sortableKeyboardCoordinates}),
    )
    return <DndContext sensors={sensors} collisionDetection={closestCenter} modifiers={[restrictToVerticalAxis]}
                onDragEnd={({active,over})=>{
                    if(busy||!over||active.id===over.id)return
                    // 按稳定键移动完整行，未落库的子项也能参与排序。
                    const from=rows.findIndex(row=>row.key===active.id)
                    const to=rows.findIndex(row=>row.key===over.id)
                    if(from>=0&&to>=0)move(from,to)
                }}>
                <SortableContext items={rows.map(row=>row.key)} strategy={verticalListSortingStrategy}>
                    {children}
                </SortableContext>
            </DndContext>
}

export const reorder = {
    'zh-Hans':'拖动排序','zh-Hant':'拖曳排序',en:'Reorder row',ja:'行の並べ替え',ko:'행 순서 변경',
    fr:'Réordonner la ligne',de:'Zeile verschieben',es:'Reordenar fila',pt:'Reordenar linha',
    it:'Riordina riga',ru:'Переместить строку',ar:'إعادة ترتيب الصف',hi:'पंक्ति का क्रम बदलें',
    id:'Urutkan baris',vi:'Sắp xếp hàng',th:'จัดลำดับแถว',tr:'Satırı taşı',nl:'Rij verplaatsen',
}[language]

type ChildRowProps = {
    table?:ChildTable; label?:string; id:number; index:number; count:number; busy:boolean
    move:(from:number,to:number)=>void; remove?:(index:number)=>void
}

export function ChildRow({table,label,id,index,count,busy,move,remove}:ChildRowProps) {
    const {setNodeRef,setActivatorNodeRef,attributes,listeners,transform,transition,isDragging}=useSortable({
        id,disabled:busy||count<2,
    })
    return <div ref={setNodeRef} className="child-row"
        style={{transform:CSS.Translate.toString(transform),transition,zIndex:isDragging?1:undefined}}>
        <Card size="small">
            <div className="child-heading">
                <Space size={2}>
                    <Button {...attributes} {...listeners} ref={setActivatorNodeRef} type="text"
                        className="child-handle" icon={<HolderOutlined/>} disabled={busy||count<2}
                        title={reorder} aria-label={reorder+' '+(index+1)}/>
                    <Typography.Text type="secondary">#{index+1}</Typography.Text>
                </Space>
                <Space size={2}>
                    <Button type="text" aria-label={moduleText.up} icon={<ArrowUpOutlined/>} disabled={busy||!index} onClick={()=>move(index,index-1)}/>
                    <Button type="text" aria-label={moduleText.down} icon={<ArrowDownOutlined/>} disabled={busy||index===count-1} onClick={()=>move(index,index+1)}/>
                    {remove&&<Button type="text" danger aria-label={rowText.remove} icon={<DeleteOutlined/>} onClick={()=>remove(index)}/>}
                </Space>
            </div>
            {table?<><Form.Item hidden name={[index,'id']}><InputNumber/></Form.Item>
            <div className="child-fields">
                {table.fields.map(col=><Cell table={table.name} index={index} key={col.name} column={col}/>)}
            </div></>:<Typography.Text style={{overflowWrap:"anywhere"}}>{label}</Typography.Text>}
        </Card>
    </div>
}

export function Children({ table }: { table: ChildTable }) {
    const busy=!!ConfigProvider.useConfig().componentDisabled
    const form=Form.useFormInstance()
    return <Form.List name={table.name}>
        {(rows,{add,remove,move},meta)=><section data-child={table.name} className="child-table">
            <div className="child-heading">
                <Space><Typography.Text strong>{table.label}</Typography.Text>
                    <Typography.Text type="secondary">{rows.length} / {table.max}</Typography.Text></Space>
                <Button icon={<PlusOutlined/>} disabled={busy||rows.length>=table.max} onClick={()=>{
                    const index=rows.length
                    const previousFocus=document.activeElement
                    add(fieldDefaults(table.fields))
                    requestAnimationFrame(()=>{
                        // 新行挂载后，用户可能已经切换到另一输入框。
                        if(document.activeElement!==previousFocus && document.activeElement!==document.body)return
                        const row=form.getFieldValue([table.name,index])
                        const field=table.fields.find(f=>(!f.only_when_required||isRequired(f.required_if,row))
                            &&form.getFieldInstance([table.name,index,f.name]))
                        if(field)form.scrollToField([table.name,index,field.name],{block:'center',focus:true})
                    })
                }}>{editorText.addRow}</Button>
            </div>
            <SortableRows rows={rows} busy={busy} move={move}>
                {rows.map(({key,name})=><ChildRow key={key} id={key} index={name} count={rows.length}
                    table={table} busy={busy} move={move} remove={remove}/>)}
            </SortableRows>
            <Form.ErrorList errors={meta.errors}/>
        </section>}
    </Form.List>
}

export function ChildDetails({table, data}:{table:ChildTable;data:unknown}) {
    if (!Array.isArray(data)) return null
    return <section className="child-table">
        <div className="child-heading">
            <Typography.Text strong>{table.label}</Typography.Text>
            <Typography.Text type="secondary">{data.length}</Typography.Text>
        </div>
        {data.length?<ChildRecords key={data[0].id} table={table} rows={data}/>:
            <Typography.Text type="secondary">{editorText.noRows}</Typography.Text>}
    </section>
}

// 详情已经过授权且限制了行数。只渲染当前页，不为每个子项请求一次详情。
function ChildRecords({table,rows}:{table:ChildTable;rows:Record<string,string|number|boolean|null|ListValue>[]}) {
    const size=10
    const [page,setPage]=useState(1)
    const current=Math.min(page,Math.ceil(rows.length/size))
    const offset=(current-1)*size
    return <>
        <table className="child-records" aria-label={table.label}>
            <thead><tr>
                <th scope="col">#</th>
                {table.fields.map(f=><th scope="col" key={f.name}>{f.label}</th>)}
            </tr></thead>
            <tbody>{rows.slice(offset,offset+size).map((row,index)=><tr key={String(row.id)}>
                <th scope="row">{offset+index+1}</th>
                {table.fields.map(f=>{
                    const value=row[f.name]
                    const label=f.options?.find(([v])=>v===value)?.[1] ??
                        (f.kind==='boolean'?(value?rowText.yes:rowText.no):String(value))
                    return <td key={f.name}>
                        <span aria-hidden="true">{f.label}</span>
                        <div>{value==null?'—':Array.isArray(value)?fieldValue(f,value):fieldValue(f,label,optionLabel(f,value,label))}</div>
                    </td>
                })}
            </tr>)}</tbody>
        </table>
        <Pagination simple={{readOnly:true}} size="small" hideOnSinglePage
            total={rows.length} current={current} pageSize={size} onChange={setPage}/>
    </>
}
