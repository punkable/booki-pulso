// Offscreen only. Do not sample the desktop or enumerate real windows here.
pub(super) fn screenshot(name:&str,w:i32,h:i32,draw:impl FnOnce(HDC)){
    use std::io::Write as _;
    unsafe{
        let dc=CreateCompatibleDC(null_mut());
        let info=BITMAPINFO{bmiHeader:BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>()as u32,biWidth:w,biHeight:-h,biPlanes:1,biBitCount:32,..Default::default()},..Default::default()};
        let mut data=null_mut();
        let bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut data,null_mut(),0);
        assert!(!data.is_null());
        let old=SelectObject(dc,bitmap);
        let font=CreateFontW(-15,0,0,0,500,0,0,0,1,0,0,5,0,wide("Segoe UI").as_ptr());
        let prev=SelectObject(dc,font);
        SetBkMode(dc,TRANSPARENT as i32);
        draw(dc);
        GdiFlush();
        let pixels=std::slice::from_raw_parts(data.cast::<u8>(),(w*h*4)as usize);
        let mut child=std::process::Command::new("ffmpeg").args(["-v","error","-y","-f","rawvideo","-pix_fmt","bgra","-s",&format!("{w}x{h}"),"-i","pipe:0","-frames:v","1","-pix_fmt","rgb24"]).arg(std::env::temp_dir().join(name)).stdin(std::process::Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(pixels).unwrap();
        assert!(child.wait().unwrap().success());
        SelectObject(dc,prev);DeleteObject(font);SelectObject(dc,old);DeleteObject(bitmap);DeleteDC(dc);
    }
}
