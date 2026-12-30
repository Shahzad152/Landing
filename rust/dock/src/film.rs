//! A film that plays without sound where it is looked at, again and again until it is let go.
use std::path::{Path, PathBuf};
use smooth_shapes::Rect;
use windows::core::*;
use windows::Foundation::Uri;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::MediaPlayer;
use windows::Win32::UI::Shell::UrlCreateFromPathW;
use windows::UI::Composition::{Compositor, ContainerVisual, SpriteVisual};
use windows_numerics::{Vector2, Vector3};

pub struct Film {
    pub path: PathBuf,
    player: MediaPlayer,
    visual: SpriteVisual,
}
impl Film {
    /// `r` in pixels, on `stage`; it covers the still picture once its first frame is there.
    pub fn play(path: &Path, r: Rect, round: f32, c: &Compositor, stage: &ContainerVisual) -> Result<Film> {
        let (mut url, mut n) = (vec![0u16; 4096], 4096);
        unsafe { UrlCreateFromPathW(&HSTRING::from(path), PWSTR(url.as_mut_ptr()), &mut n, 0)?; }
        let player = MediaPlayer::new()?;
        player.CommandManager()?.SetIsEnabled(false)?; // (it is no music for the keys and the Media widget)
        player.SetIsMuted(true)?;
        player.SetIsLoopingEnabled(true)?;
        player.SetSource(&MediaSource::CreateFromUri(&Uri::CreateUri(&HSTRING::from_wide(&url[..n as usize]))?)?)?;
        let visual = c.CreateSpriteVisual()?;
        player.SetSurfaceSize(windows::Foundation::Size { Width: r.w, Height: r.h })?;
        visual.SetBrush(&c.CreateSurfaceBrushWithSurface(&player.GetSurface(c)?.CompositionSurface()?)?)?;
        visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
        visual.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        let g = c.CreateRoundedRectangleGeometry()?;
        g.SetSize(Vector2 { X: r.w, Y: r.h })?;
        g.SetCornerRadius(Vector2 { X: round, Y: round })?;
        visual.SetClip(&c.CreateGeometricClipWithGeometry(&g)?)?;
        stage.Children()?.InsertAtTop(&visual)?;
        player.Play()?;
        Ok(Film { path: path.into(), player, visual })
    }
}
impl Drop for Film {
    fn drop(&mut self) {
        if let Ok(p) = self.visual.Parent() {
            let _ = p.Children().and_then(|c| c.Remove(&self.visual));
        }
        let _ = self.player.Close();
    }
}
