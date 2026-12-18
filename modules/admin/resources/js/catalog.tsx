import {useState} from 'react'
import {Button, Drawer, Input, Modal, Switch, Tag} from 'antd'
import {AppstoreOutlined, SearchOutlined} from '@ant-design/icons'
import {language, text} from './languages'
import {Icon, type MenuItem} from './workspace'
import './catalog.css'

const tr=(cn:string,tw:string,en:string)=>language==='zh-Hans'?cn:language==='zh-Hant'?tw:en
const title=tr('全部菜单','全部選單','All menus')
const pending=tr('未接入','未接入','Not connected')
const available=tr('仅显示已接入','僅顯示已接入','Connected only')
type Leaf={id:string;label:string;keys:string[];scope:string}
type Section={name:string;pages:Leaf[]}
type Group={name:string;icon:string;sections:Section[]}
const page=(id:string,keys:string,cn:string,tw:string,en:string,scope=''):Leaf=>({id,keys:keys.split('|'),label:tr(cn,tw,en),scope})
const section=(name:string,...pages:Leaf[]):Section=>({name,pages})
const group=(name:string,icon:string,...sections:Section[]):Group=>({name,icon,sections})

// 只描述导航位置，不注册路由或授予权限。实际链接必须来自当前会话的可见菜单。
const catalog=[
    group(text.home,'',
        section(tr('日常工作','日常工作','Daily work'),page('W01','','控制台','控制台','Console')),
        section(tr('数据分析','資料分析','Analytics'),page('W02','@overview','数据概览','資料概覽','Overview'))),
    group(tr('内容管理','內容管理','Content'),'articles',
        section(tr('文章与审核','文章與審核','Publishing'),
            page('B01','articles|blog-articles','文章管理','文章管理','Articles','草稿、正文编辑、发布与版本'),
            page('B02','reviews','审核中心','審核中心','Review center','待审内容、审核记录、通过与退回'),
            page('B03','comments','评论管理','留言管理','Comments','评论审核、回复与屏蔽')),
        section(tr('分类与标签','分類與標籤','Taxonomy'),
            page('B04','categories','分类管理','分類管理','Categories','分类树、排序与移动'),
            page('B05','tags','标签管理','標籤管理','Tags','标签维护、合并与文章关联')),
        section(tr('社区管理','社群管理','Community'),
            page('B06','forum-boards','版块管理','版面管理','Boards','版块层级、版主与发帖权限'),
            page('B07','forum-topics','主题管理','主題管理','Topics','主题、置顶、精华与锁定'),
            page('B08','forum-replies','回复管理','回覆管理','Replies','楼层、引用、审核与恢复'),
            page('B09','forum-reports','举报处理','檢舉處理','Reports','举报证据、分派与处理结果'),
            page('B10','forum-appeals','违规与申诉','違規與申訴','Appeals','违规记录、处罚与复核'))),
    group(tr('用户与权限','使用者與權限','Users & access'),'@members',
        section(tr('账号与分组','帳號與分組','Accounts'),
            page('U01','@members','用户管理','使用者管理','User management'),
            page('U02','user-groups','用户分组','使用者分組','User groups','用户分组、成员维护与批量迁移')),
        section(tr('访问控制','存取控制','Access control'),
            page('U03','roles','角色管理','角色管理','Roles'),page('U04','@permissions','权限管理','權限管理','Permissions'),
            page('U05','menus','菜单管理','選單管理','Menus'),page('U06','data-scopes','数据权限','資料權限','Data scopes','角色、部门树、数据范围与权限预览')),
        section(tr('组织架构','組織架構','Organization'),
            page('U07','@companies','组织管理','組織管理','Organizations'),page('U08','organization','部门管理','部門管理','Departments'),
            page('U09','@positions','岗位管理','職位管理','Positions'),page('U10','@assignments','成员任职','成員任職','Assignments'))),
    group(tr('系统管理','系統管理','System'),'settings',
        section(tr('系统设置','系統設定','Settings'),
            page('S01','site-settings','网站设置','網站設定','Website','站点信息、地区、备案与搜索设置'),
            page('S02','settings','后台外观','後台外觀','Appearance','后台名称、品牌色与默认布局'),
            page('S03','security-settings','注册与安全','註冊與安全','Registration & security','注册、验证码、登录策略与会话期限'),
            page('S04','storage-settings','上传与存储','上傳與儲存','Storage','文件类型、大小、磁盘和访问权限'),
            page('S05','message-settings','邮件与短信','郵件與簡訊','Mail & SMS','发送渠道、签名、模板与测试发送'),
            page('S06','parameters','参数配置','參數設定','Parameters','已登记参数、默认值、覆盖与重置')),
        section(tr('数据字典','資料字典','Dictionaries'),
            page('S07','dictionary-types','字典类型','字典類型','Dictionary types','类型标识、名称、状态与引用'),
            page('S08','dictionary-items','字典项目','字典項目','Dictionary entries','字典值、多语标签、颜色与排序')),
        section(tr('文件管理','檔案管理','Files'),page('S09','media','媒体库','媒體庫','Media library')),
        section(tr('消息与协作','訊息與協作','Communication'),
            page('S10','announcements','系统公告','系統公告','Announcements','公告发布、受众与有效期'),
            page('S11','message-templates','消息模板','訊息範本','Templates','发送渠道、模板变量与版本'),
            page('S12','send-message','发送消息','傳送訊息','Send message','接收人、内容、预览与计划发送'),
            page('S13','deliveries','发送记录','傳送記錄','Delivery history','发送结果、失败原因与重试'),
            page('S14','team-tasks','团队待办','團隊待辦','Team tasks','派发、负责人、期限与完成情况')),
        section(tr('数据交换','資料交換','Data exchange'),page('S15','transfers','导入导出任务','匯入匯出任務','Imports & exports','任务进度、文件下载与失败清单'))),
    group(tr('日志审计','稽核日誌','Audit'),'audit',
        section(tr('访问与变更','存取與變更','Access & changes'),page('J01','@logins','登录日志','登入日誌','Sign-in log'),page('J02','audit','操作日志','操作日誌','Activity log')),
        section(tr('风险与故障','風險與故障','Risk & errors'),page('J03','security-events','安全事件','安全事件','Security events','风险类型、级别与处置记录'),page('J04','exceptions','异常日志','例外日誌','Exceptions','异常聚合、影响范围与脱敏上下文'))),
    group(tr('系统监控','系統監控','Monitoring'),'@system',
        section(tr('用户会话','使用者工作階段','Sessions'),page('M01','sessions','在线用户','線上使用者','Online users','会话、设备、最近活动与强制退出')),
        section(tr('后台任务','背景工作','Background work'),page('M02','@queue','队列监控','佇列監控','Queue monitor','队列积压、吞吐与 Worker'),page('M03','@failures','失败任务','失敗任務','Failed jobs','异常摘要、单项与批量重试'),page('M04','@batches','批次管理','批次管理','Job batches','进度、成功失败统计与取消'),page('M05','@schedule','定时任务','排程任務','Scheduled tasks','执行历史、运行结果与手动触发')),
        section(tr('运行环境','執行環境','Runtime'),page('M06','@cache','缓存状态','快取狀態','Cache status'),page('M07','@system','系统信息','系統資訊','System information'),page('M08','@health','服务状态','服務狀態','Service health','数据库、缓存与队列健康度及延迟'))),
    group(tr('开发工具','開發工具','Developer tools'),'@routes',
        section(tr('资源开发','資源開發','Resources'),page('T01','generator','CRUD 生成器','CRUD 產生器','CRUD generator','模型、字段映射、生成预览与下载'),page('T02','schema','数据表结构','資料表結構','Database schema','数据表、列、索引与外键')),
        section(tr('接口管理','介面管理','API'),page('T03','@routes','路由查看','路由檢視','Routes'),page('T04','api-docs','接口文档','介面文件','API docs','OpenAPI 接口、参数与响应示例'),page('T05','api-console','接口调试','介面測試','API console','请求参数、测试与响应预览')),
        section(tr('扩展管理','擴充管理','Extensions'),page('T06','@packages','扩展清单','擴充清單','Packages'),page('T07','features','功能开关','功能開關','Feature flags','功能状态、作用范围与变更记录'))),
]

export function resolveCatalog(navigation:MenuItem[]){
    const visible=new Map(navigation.filter(m=>!m.personal).map(m=>[m.resource,m]))
    return catalog.map(g=>({...g,sections:g.sections.map(s=>({...s,pages:s.pages.map(p=>({...p,item:p.keys.map(k=>visible.get(k)).find(Boolean)}))}))}))
}
export type Catalog=ReturnType<typeof resolveCatalog>
export function useCatalog(){
    const [open,setOpen]=useState(()=>new URLSearchParams(location.search).get('menu')==='all')
    const [preview,setPreview]=useState<Leaf>()
    const [query,setQuery]=useState('')
    const [only,setOnly]=useState(false)
    const trigger=(compact:boolean)=><Button className="catalog-trigger" type="text" icon={<AppstoreOutlined/>} aria-label={title} onClick={()=>setOpen(true)}>{!compact&&title}</Button>
    function view(groups:Catalog,go:(key:string)=>void){
        const term=query.trim().toLowerCase()
        const filtered=groups.map(g=>({...g,sections:g.sections.map(s=>({...s,pages:s.pages.filter(p=>(!only||p.item)&&`${g.name} ${s.name} ${p.label} ${p.id} ${p.keys.join(' ')}`.toLowerCase().includes(term))})).filter(s=>s.pages.length)})).filter(g=>g.sections.length)
        const count=filtered.flatMap(g=>g.sections.flatMap(s=>s.pages)).length
        return <><Drawer title={`${title} · ${count}`} size="min(1100px, 100vw)" open={open} onClose={()=>setOpen(false)}>
            <div className="catalog-tools"><Input allowClear prefix={<SearchOutlined/>} placeholder={tr('搜索菜单、目录或编号','搜尋選單、目錄或編號','Search menus, sections or IDs')} value={query} onChange={e=>setQuery(e.target.value)}/><Switch size="small" checked={only} onChange={setOnly} aria-label={available}/>{available}</div>
            <div className="catalog-map">{filtered.map(g=><section key={g.name}><h3><Icon name={g.icon}/> {g.name}</h3>{g.sections.map(s=><div key={s.name}><h4>{s.name}</h4>{s.pages.map(p=><button key={p.id} data-page={p.id} onClick={()=>{if(!p.item)return setPreview(p);setOpen(false);go(p.item.resource)}}>{p.label}{!p.item&&<small>{pending}</small>}</button>)}</div>)}</section>)}</div>
            {!count&&<p>{tr('没有匹配的菜单','沒有符合的選單','No matching menus')}</p>}
        </Drawer><Modal open={!!preview} title={preview?.label} onCancel={()=>setPreview(undefined)} footer={null}>
            <Tag>{preview?.id}</Tag><Tag color="gold">{pending}</Tag>
            {language==='zh-Hans'&&preview?.scope&&<p>{preview.scope}</p>}
            <p>{tr('当前站点尚未提供此入口，或当前账号没有访问权限。','目前站點尚未提供此入口，或目前帳號沒有存取權限。','This page is not enabled for this site or account.')}</p>
        </Modal></>
    }
    return {trigger,view,setPreview,pending}
}
