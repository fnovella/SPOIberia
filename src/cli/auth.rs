use super::output::print_output;
use super::{AuthCommand, CliContext};
use anyhow::Result;
use serde_json::json;

pub(super) async fn run_auth_command(ctx: &CliContext, action: &AuthCommand) -> Result<()> {
    match action {
        AuthCommand::Status => {
            if let Some(sess) = ctx.auth.load_session()? {
                let payload = json!({
                    "authenticated": true,
                    "tenant_id": sess.tenant_id,
                    "client_id": sess.client_id,
                    "user_upn": sess.user_upn,
                    "user_display_name": sess.user_display_name,
                    "root_site_url": sess.root_site_url,
                    "cached_resources": sess.tokens.keys().collect::<Vec<_>>(),
                });
                print_output(&payload, ctx.format, || {
                    println!("Estado: AUTENTICADO");
                    println!("Usuario: {} ({})", sess.user_display_name.unwrap_or_default(), sess.user_upn.unwrap_or_default());
                    println!("Tenant:  {}", sess.tenant_id);
                    println!("Root SPO: {}", sess.root_site_url.unwrap_or_default());
                })?;
            } else {
                let payload = json!({ "authenticated": false });
                print_output(&payload, ctx.format, || {
                    println!("Estado: NO AUTENTICADO (ejecuta `spoiberia auth login`)");
                })?;
            }
        }
        AuthCommand::Login {
            device_code,
            email,
            tenant,
            client_id,
        } => {
            let mut target = email.clone().or_else(|| tenant.clone());
            if target.is_none()
                && ctx.auth.detect_default_login_hint().is_none()
                && !ctx.non_interactive
            {
                use std::io::Write;
                eprint!("Correo corporativo M365 (ej. usuario@dominio.com): ");
                let _ = std::io::stderr().flush();
                let mut line = String::new();
                std::io::stdin().read_line(&mut line)?;
                let trimmed = line.trim().to_string();
                if !trimmed.is_empty() {
                    target = Some(trimmed);
                }
            }
            let sess = if *device_code {
                let (prompt, t, c) = ctx.auth
                    .start_device_code(target.as_deref(), client_id.as_deref())
                    .await?;
                eprintln!("{}", prompt.message);
                ctx.auth.poll_device_code(&prompt, &t, &c).await?
            } else {
                eprintln!("Abriendo el navegador para iniciar sesión en Microsoft 365...");
                ctx.auth.login_interactive_browser(target.as_deref(), client_id.as_deref())
                    .await?
            };
            let (me, root) = ctx.graph.get_me_and_root_site().await?;
            let payload = json!({
                "status": "AUTHENTICATED",
                "tenant_id": sess.tenant_id,
                "user_upn": me.user_principal_name.or(me.mail),
                "display_name": me.display_name,
                "root_site_url": root.web_url,
            });
            print_output(&payload, ctx.format, || {
                println!("✓ Sesión iniciada correctamente como {} ({})", payload["display_name"], payload["user_upn"]);
            })?;
        }
        AuthCommand::Logout => {
            ctx.auth.logout()?;
            let payload = json!({ "status": "LOGGED_OUT" });
            print_output(&payload, ctx.format, || {
                println!("✓ Sesión cerrada correctamente.");
            })?;
        }
    }
    Ok(())
}
