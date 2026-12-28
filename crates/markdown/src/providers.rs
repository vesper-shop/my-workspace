use futures_util::stream::{self, StreamExt};
use md_dialect::{ArticleMetadata, EmbedError, embed};
use std::collections::{HashMap, HashSet};

const CONCURRENCY: usize = 4;

pub(crate) async fn read(
    source: &str,
    articles: HashMap<String, ArticleMetadata>,
) -> Result<embed::Data, EmbedError> {
    let references = embed::references(source)?;
    let (repositories, links, tweets, telegram_posts, memos, photos) = futures_util::join!(
        resolve(references.repositories, |repo| async move {
            github::read_repository(&repo).await
        }),
        resolve(references.links, |url| async move {
            link_preview::read(&url).await
        }),
        resolve(references.tweets, |url| async move {
            link_preview::twitter::read(&url).await
        }),
        resolve(references.telegram_posts, |url| async move {
            link_preview::telegram::read(&url).await
        }),
        resolve(references.memos, |url| async move {
            let memo = link_preview::memos::read(&url).await?;
            Ok(embed::Memo {
                html: crate::render_memo(&memo.source),
                date: memo.date_published,
            })
        }),
        resolve(references.photos, |url| async move {
            link_preview::moment::read(&url).await
        }),
    );
    let mut data = embed::Data {
        repositories,
        links,
        tweets,
        telegram_posts,
        memos,
        photos,
        stocks: HashMap::new(),
        articles,
    };
    if !references.stocks.is_empty() {
        match market_data::stocks::read(references.stocks.iter().cloned().collect()).await {
            Ok(report) => {
                for stock in report.stocks {
                    data.stocks.insert(stock.symbol.clone(), Ok(stock));
                }
                for failure in report.failures {
                    data.stocks.insert(failure.symbol, Err(failure.message));
                }
            }
            Err(error) => {
                for symbol in references.stocks {
                    data.stocks.insert(symbol, Err(error.clone()));
                }
            }
        }
    }
    Ok(data)
}

async fn resolve<T, F>(
    keys: HashSet<String>,
    read: impl Fn(String) -> F,
) -> HashMap<String, Result<T, String>>
where
    F: Future<Output = Result<T, String>>,
{
    stream::iter(keys)
        .map(|key| {
            let item = read(key.clone());
            async move { (key, item.await) }
        })
        .buffer_unordered(CONCURRENCY)
        .collect()
        .await
}
