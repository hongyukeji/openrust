import { ArrowDownOutlined, ArrowUpOutlined, DeleteOutlined, PlusOutlined } from '@ant-design/icons'
import { Button, Card, Descriptions, Form, Input, InputNumber, Select, Space, Switch, Typography } from 'antd'
import { fieldValue, inputType, type ValueField } from './field-value'
import { editorText, moduleText, rowText } from './languages'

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

export function Children({ table }: { table: ChildTable }) {
    return <Form.List name={table.name}>
        {(rows,{add,remove,move},meta)=><section data-child={table.name} className="child-table">
            <div className="child-heading">
                <Space><Typography.Text strong>{table.label}</Typography.Text>
                    <Typography.Text type="secondary">{rows.length} / {table.max}</Typography.Text></Space>
                <Button icon={<PlusOutlined/>} disabled={rows.length>=table.max} onClick={()=>add(Object.fromEntries(table.fields.filter(f=>f.initial).map(f=>[f.name,f.initial])))}>{editorText.addRow}</Button>
            </div>
            {rows.map(({key,name})=><Card size="small" key={key}>
                <div className="child-heading">
                    <Typography.Text type="secondary">#{name+1}</Typography.Text>
                    <Space size={2}>
                        <Button type="text" aria-label={moduleText.up} icon={<ArrowUpOutlined/>} disabled={!name} onClick={()=>move(name,name-1)}/>
                        <Button type="text" aria-label={moduleText.down} icon={<ArrowDownOutlined/>} disabled={name===rows.length-1} onClick={()=>move(name,name+1)}/>
                        <Button type="text" danger aria-label={rowText.remove} icon={<DeleteOutlined/>} onClick={()=>remove(name)}/>
                    </Space>
                </div>
                <Form.Item hidden name={[name,'id']}><InputNumber/></Form.Item>
                <div className="child-fields">
                    {table.fields.map(col=><Cell table={table.name} index={name} key={col.name} column={col}/>)}
                </div>
            </Card>)}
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
