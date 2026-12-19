import { ArrowDownOutlined, ArrowUpOutlined, DeleteOutlined, PlusOutlined } from '@ant-design/icons'
import { Button, Card, Descriptions, Form, Input, InputNumber, Select, Space, Switch, Typography } from 'antd'
import { language, rowText } from './languages'

type Column = {
    name: string
    label: string
    kind: 'text' | 'textarea' | 'integer' | 'boolean'
    initial?: string
    required: boolean
    required_if?: [string,string]
    options?: [string,string][]
}
export type ChildTable = { name: string; label: string; fields: Column[]; writable: boolean; max: number }

const labels = language === 'zh-Hans' ? ['添加一行','上移','下移','暂无记录'] :
    language === 'zh-Hant' ? ['新增一列','上移','下移','尚無記錄'] : ['Add row','Move up','Move down','No records']

function Cell({ table, index, column }: { table: string; index: number; column: Column }) {
    const condition = column.required_if
    const form = Form.useFormInstance()
    const value = Form.useWatch(values => condition && values[table]?.[index]?.[condition[0]], form)
    const required = column.required || (!!condition && value === condition[1])
    return <Form.Item label={column.label} name={[index,column.name]} required={required}
        rules={required ? [{required: true, whitespace: column.kind==='text'}] : []}
        valuePropName={column.kind==='boolean'?'checked':'value'}>
        {column.options ? <Select options={column.options.map(([value,label])=>({value,label}))}/> :
            column.kind==='boolean' ? <Switch/> : column.kind==='integer' ? <InputNumber precision={0}/> :
            column.kind==='textarea' ? <Input.TextArea autoSize={{minRows:2,maxRows:6}}/> : <Input/>}
    </Form.Item>
}

export function Children({ table }: { table: ChildTable }) {
    return <Form.List name={table.name}>
        {(rows,{add,remove,move},meta)=><section data-child={table.name} className="child-table">
            <div className="child-heading">
                <Space><Typography.Text strong>{table.label}</Typography.Text>
                    <Typography.Text type="secondary">{rows.length} / {table.max}</Typography.Text></Space>
                <Button icon={<PlusOutlined/>} disabled={rows.length>=table.max} onClick={()=>add(Object.fromEntries(table.fields.filter(f=>f.initial).map(f=>[f.name,f.initial])))}>{labels[0]}</Button>
            </div>
            {rows.map(({key,name})=><Card size="small" key={key}>
                <div className="child-heading">
                    <Typography.Text type="secondary">#{name+1}</Typography.Text>
                    <Space size={2}>
                        <Button type="text" aria-label={labels[1]} icon={<ArrowUpOutlined/>} disabled={!name} onClick={()=>move(name,name-1)}/>
                        <Button type="text" aria-label={labels[2]} icon={<ArrowDownOutlined/>} disabled={name===rows.length-1} onClick={()=>move(name,name+1)}/>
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
        {!data.length && <Typography.Text type="secondary">{labels[3]}</Typography.Text>}
        {data.map(row=><Descriptions key={row.id} bordered size="small" column={1}
            items={table.fields.map(f=>({key:f.name,label:f.label,children:
                f.options?.find(([v])=>v===row[f.name])?.[1] ?? (row[f.name] == null ? '—' : String(row[f.name]))}))}/>)}
    </section>
}
