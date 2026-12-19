import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { DefaultNotFound } from 'fumadocs-ui/layouts/home/not-found';
import { Provider, type ProviderProps } from '@/components/provider';
import { baseOptions } from '@/lib/layout.shared';

export function NotFound(props: ProviderProps) {
  return (
    <Provider {...props}>
      <HomeLayout {...baseOptions()}>
        <DefaultNotFound />
      </HomeLayout>
    </Provider>
  );
}
