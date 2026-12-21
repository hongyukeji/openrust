import {useEffect,useState} from 'react'
import {Alert,Button,Card,Descriptions,Drawer,Input,Select,Space,Table,Tag,Typography} from 'antd'
import type {Request} from './roles'
import {language} from './languages'

type Package={name:string;version:string}
type Entry={name:string;module:boolean;selected:boolean|null;compiled:boolean;requires:string[]|null;package:string|null;version:string|null;configuration:string|null}
const [name,type,state,detail,dependency,config,active,inactive,compiled,declared,unknown,extension,business,discovered,restart,loaded,helper]=language==='zh-Hans'
    ?['名称','类型','状态','详情','所需功能','已加载配置组','是','否','当前进程','默认清单','未知','官方功能','业务模块','已发现的包','在应用根目录预览操作。确认依赖与任务状态后再去掉 --dry-run，重编译并重启常驻进程。','已加载','配置组存在不代表凭据可用。停用保留配置及数据。']
    :language==='zh-Hant'
    ?['名稱','類型','狀態','詳細資料','所需功能','已載入設定群組','是','否','目前程序','預設清單','未知','官方功能','業務模組','已探索的套件','在應用根目錄預覽操作。確認依賴與任務狀態後再移除 --dry-run，重新編譯並重新啟動常駐程序。','已載入','設定群組存在不代表憑證可用。停用保留設定與資料。']
    :['Name','Type','Status','Details','Required features','Loaded config group','Yes','No','Running binary','Default manifest','Unknown','Official feature','Module','Discovered packages','Preview in the project root. Check dependencies and jobs before removing --dry-run. Rebuild and restart long-running processes.','Loaded','A config group does not verify credentials. Disabling keeps settings and data.']
const yes=(value:boolean|null)=>value===null?unknown:value?active:inactive
const values=(items:string[])=>items.map(value=>({label:value,value}))
export function ExtensionCatalog({request,title,check}:{request:Request;title:string;check?:React.ReactNode}){
    const [term,search]=useState('')
    const [kind,filter]=useState<string>()
    const [enabled,toggle]=useState<string>()
    const [selected,choose]=useState<Entry>()
    const [error,fail]=useState('')
    const [rows,show]=useState<Entry[]>()
    const [packages,discover]=useState<Package[]>([])
    useEffect(()=>{
        let mounted=true
        request<Package[]>('dashboard/packages').then(r=>{if(mounted)discover(r.data)}).catch(e=>{if(mounted)fail(e.message)})
        request<Entry[]>('dashboard/extensions').then(r=>{if(mounted)show(r.data)}).catch(e=>{if(mounted)fail(e.message)})
        return ()=>{mounted=false}
    },[request])
    function matches(input:string){return input.toLowerCase().includes(term.trim().toLowerCase())}
    return <Space orientation="vertical" style={{width:'100%'}}>
        <Card loading={!rows&&!error} title={title}>
            {error&&<Alert type="error" title={error}/>}
            <Space wrap>
                <Input aria-label={name} placeholder={name} value={term} onChange={e=>search(e.target.value)} allowClear/>
                <Select aria-label={type} placeholder={type} options={values([extension,business])} allowClear style={{width:174}} onChange={filter}/>
                <Select aria-label={state} placeholder={compiled} options={values([active,inactive])} allowClear style={{width:160}} onChange={toggle}/>
            </Space>
            <Table size="small" rowKey="name" scroll={{x:740}} dataSource={rows?.filter(item=>
                (!kind||kind===(item.module?business:extension))&&(!enabled||yes(item.compiled)===enabled)
                &&(matches(item.name)||matches(item.package??'')))} columns={[
                {title:name,dataIndex:'name'},
                {title:type,render:(_,item)=>item.module?business:extension},
                {title:'SemVer',dataIndex:'version',render:v=>v??'—'},
                {title:declared,dataIndex:'selected',render:yes},
                {title:compiled,dataIndex:'compiled',render:v=><Tag color={v?'green':'default'}>{yes(v)}</Tag>},
                {title:detail,render:(_,item)=><Button onClick={()=>choose(item)}>{detail}</Button>},
            ]}/>
            <Drawer title={selected?.name} open={!!selected} onClose={()=>choose(undefined)}>
                {selected&&<>
                    <Descriptions column={1} items={[
                        {label:loaded,children:selected.package??'—'},
                        {label:dependency,children:selected.requires===null?unknown:selected.requires.join(', ')||'—'},
                        {label:config,children:selected.configuration??'—'},
                    ]}/>
                    <Typography.Paragraph>{helper}</Typography.Paragraph>
                    <Typography.Paragraph>{restart}</Typography.Paragraph>
                    {['install','uninstall'].map(command=><Typography.Paragraph code key={command} copyable>{'./artisan '+command+':'+selected.name+' --dry-run'}</Typography.Paragraph>)}
                    {check}
                </>}
            </Drawer>
        </Card>
        <Card title={discovered}>
            <Table size="small" rowKey="name" dataSource={packages.filter(p=>matches(p.name))} columns={[
                {title:name,dataIndex:'name'},{title:'SemVer',dataIndex:'version'},
            ]}/>
        </Card>
    </Space>
}
