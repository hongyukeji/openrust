// 日期筛选按浏览器当地日历计算，在夏令时切换日也取下一天的零点。
export function dayBoundary(value:string,next=false){
    const day=new Date(`${value}T00:00:00`)
    if(next)day.setDate(day.getDate()+1)
    return String(day.getTime()/1000)
}
