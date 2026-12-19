import { closestCenter, DndContext, KeyboardSensor, PointerSensor, useSensor, useSensors } from '@dnd-kit/core'
import { restrictToVerticalAxis } from '@dnd-kit/modifiers'
import { SortableContext, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from '@dnd-kit/sortable'
import { CSS } from '@dnd-kit/utilities'
import { HolderOutlined, ArrowDownOutlined, ArrowUpOutlined, DeleteOutlined, PlusOutlined } from '@ant-design/icons'
import { Button, Card, ConfigProvider, Descriptions, Form, Input, InputNumber, Select, Space, Switch, Typography } from 'antd'
import { fieldValue, inputType, type ValueField } from './field-value'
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
        rules={required ? [{required: true, whitespace: column.kind==='text'}] : []}
        valuePropName={column.kind==='boolean'?'checked':'value'}>
        {column.options ? <Select options={column.options.map(([value,label])=>({value,label}))}/> :
            column.kind==='boolean' ? <Switch/> : column.kind==='integer' ? <InputNumber precision={0}/> :
            column.kind==='textarea' ? <Input.TextArea autoSize={{minRows:2,maxRows:6}}/> : <Input type={inputType(column)}/>}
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

const reorder = {
    'zh-Hans':'拖动排序','zh-Hant':'拖曳排序',en:'Reorder row',ja:'行の並べ替え',ko:'행 순서 변경',
    fr:'Réordonner la ligne',de:'Zeile verschieben',es:'Reordenar fila',pt:'Reordenar linha',
    it:'Riordina riga',ru:'Переместить строку',ar:'إعادة ترتيب الصف',hi:'पंक्ति का क्रम बदलें',
    id:'Urutkan baris',vi:'Sắp xếp hàng',th:'จัดลำดับแถว',tr:'Satırı taşı',nl:'Rij verplaatsen',
}[language]

type ChildRowProps = {
    table:ChildTable; id:number; index:number; count:number; busy:boolean
    move:(from:number,to:number)=>void; remove:(index:number)=>void
}

function ChildRow({table,id,index,count,busy,move,remove}:ChildRowProps) {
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
                    <Button type="text" danger aria-label={rowText.remove} icon={<DeleteOutlined/>} onClick={()=>remove(index)}/>
                </Space>
            </div>
            <Form.Item hidden name={[index,'id']}><InputNumber/></Form.Item>
            <div className="child-fields">
                {table.fields.map(col=><Cell table={table.name} index={index} key={col.name} column={col}/>)}
            </div>
        </Card>
    </div>
}

export function Children({ table }: { table: ChildTable }) {
    const busy=!!ConfigProvider.useConfig().componentDisabled
    const sensors=useSensors(
        useSensor(PointerSensor,{activationConstraint:{distance:6}}),
        useSensor(KeyboardSensor,{coordinateGetter:sortableKeyboardCoordinates}),
    )
    return <Form.List name={table.name}>
        {(rows,{add,remove,move},meta)=><section data-child={table.name} className="child-table">
            <div className="child-heading">
                <Space><Typography.Text strong>{table.label}</Typography.Text>
                    <Typography.Text type="secondary">{rows.length} / {table.max}</Typography.Text></Space>
                <Button icon={<PlusOutlined/>} disabled={busy||rows.length>=table.max} onClick={()=>add(Object.fromEntries(table.fields.filter(f=>f.initial).map(f=>[f.name,f.initial])))}>{editorText.addRow}</Button>
            </div>
            <DndContext sensors={sensors} collisionDetection={closestCenter} modifiers={[restrictToVerticalAxis]}
                onDragEnd={({active,over})=>{
                    if(busy||!over||active.id===over.id)return
                    // 以 Form.List 的稳定键定位，移动完整行，未落库的子项没有数据库编号。
                    const from=rows.findIndex(row=>row.key===active.id)
                    const to=rows.findIndex(row=>row.key===over.id)
                    if(from>=0&&to>=0)move(from,to)
                }}>
                <SortableContext items={rows.map(row=>row.key)} strategy={verticalListSortingStrategy}>
                    {rows.map(({key,name})=><ChildRow key={key} id={key} index={name} count={rows.length}
                        table={table} busy={busy} move={move} remove={remove}/>)}
                </SortableContext>
            </DndContext>
            <Form.ErrorList errors={meta.errors}/>
        </section>}
    </Form.List>
}

export function ChildDetails({table, data}:{table:ChildTable;data:unknown}) {
    if (!Array.isArray(data)) return null
    return <section className="child-table">
        <Typography.Text strong>{table.label}</Typography.Text>
        {!data.length && <Typography.Text type="secondary">{editorText.noRows}</Typography.Text>}
        {data.map(row=><Descriptions key={row.id} bordered size="small" column={1}
            items={table.fields.map(f=>({key:f.name,label:f.label,children:
                row[f.name]==null?'—':fieldValue(f,
                    f.options?.find(([v])=>v===row[f.name])?.[1] ??
                    (f.kind==='boolean'?(row[f.name]?rowText.yes:rowText.no):String(row[f.name])))}))}/>)}
    </section>
}
