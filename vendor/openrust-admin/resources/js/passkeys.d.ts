declare module '*/stubs/starter/passkeys.js' {
    type Routes={options:string;submit:string}
    export const Passkeys:{
        configure(options:{fetch:{headers:Record<string,string>}}):void
        register(options:{routes:Routes;name:string}):Promise<{name:string;id:string}>
        verify(options:{routes:Routes}):Promise<unknown>
    }
}
